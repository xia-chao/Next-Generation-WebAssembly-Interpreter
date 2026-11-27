/*!
独立核心的功能入口；输出由调用方保存。
*/
use {ngwi_logger as _, thiserror as _, wasmparser as _, wast as _};
mod runner {
    use ngwi_interpreter::{InterpreterError, Limits, Module, Value};
    #[cfg(feature = "native-jit")]
    use ngwi_native as _;
    pub fn run() -> Result<(), Box<dyn std::error::Error>> {
        let path = std::env::args()
            .nth(1)
            .ok_or("expected a WAT or Wasm path")?;
        let bytes = std::fs::read(&path)?;
        let wasm = wat::parse_bytes(&bytes)?;
        let args = std::env::args()
            .skip(2)
            .map(|value| value.parse::<i32>().map(Value::I32))
            .collect::<Result<Vec<_>, _>>()?;
        let limits = Limits {
            fuel: 100_000,
            max_call_depth: 64,
            max_stack_values: 10_000,
        };
        match Module::load(&wasm).and_then(|module| module.invoke("run", &args, limits)) {
            Ok(values) => println!(
                "{}",
                serde_json::json!({"engine":"ngwi-interpreter","status":"returned","values":format!("{values:?}")})
            ),
            Err(error) => {
                let detail = match &error {
                    InterpreterError::Trap {
                        kind,
                        function,
                        offset,
                    } => {
                        serde_json::json!({"kind":format!("{kind:?}"),"function":function,"offset":offset})
                    }
                    InterpreterError::Exception {
                        reference,
                        tag,
                        payload,
                    } => {
                        serde_json::json!({"kind":"Exception","reference":reference,"tag":tag,"payload":format!("{payload:?}")})
                    }
                    InterpreterError::Instantiation(kind) => {
                        serde_json::json!({"kind":format!("{kind:?}"),"phase":"instantiate"})
                    }
                    InterpreterError::Unsupported { feature, offset } => {
                        serde_json::json!({"kind":"Unsupported","feature":feature,"offset":offset})
                    }
                    _ => serde_json::json!({"kind":"Other"}),
                };
                println!(
                    "{}",
                    serde_json::json!({"engine":"ngwi-interpreter","status":"error","message":error.to_string(),"detail":detail})
                );
                return Err(error.into());
            }
        }
        Ok(())
    }
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    runner::run()
}

/*!
加载实验将输入解析与执行核验放在计时外，批次包含模块加载与销毁。
*/
mod runner {
    use ngwi_interpreter::{Limits, Module, Value};
    use ngwi_logger::{Level, Stage, Trace};
    #[cfg(feature = "native-jit")]
    use ngwi_native as _;
    use serde_json::json;
    use std::{error::Error, hint::black_box, time::Instant};
    use {thiserror as _, wasmparser as _, wast as _};

    fn batch(wasm: &[u8], iterations: u64) -> Result<u64, Box<dyn Error>> {
        let start = Instant::now();
        for _ in 0..iterations {
            drop(black_box(Module::load(black_box(wasm))?));
        }
        Ok(u64::try_from(start.elapsed().as_nanos())?)
    }

    pub fn run() -> Result<(), Box<dyn Error>> {
        let arguments = std::env::args().skip(1).collect::<Vec<_>>();
        let [input, argument, expected, iterations, log] = arguments.as_slice() else {
            return Err(
                "usage: prepare <wat-or-wasm> <i32-arg> <i32-result> <iterations> <jsonl>".into(),
            );
        };
        let argument = argument.parse::<i32>()?;
        let expected = expected.parse::<i32>()?;
        let iterations = iterations.parse::<u64>()?;
        if iterations == 0 {
            return Err("iterations must be positive".into());
        }
        let source = std::fs::read(input)?;
        let wasm = wat::parse_bytes(&source)?;
        let module = Module::load(&wasm)?;
        let limits = Limits {
            fuel: 10_000_000,
            max_call_depth: 64,
            max_stack_values: 10_000,
        };
        let mut instance = module.instantiate(limits)?;
        let result = instance.invoke("run", &[Value::I32(argument)], limits)?;
        if result.as_slice() != [Value::I32(expected)] {
            return Err("unexpected preparation oracle result".into());
        }
        let mut trace = Trace::to_jsonl(log)?;
        trace.record(Level::Info, Stage::Execution, input, "preparation oracle complete", json!({"argument":argument,"expected_result":expected,"result":expected,"module_bytes":wasm.len()}))?;
        let warmup_ns = batch(&wasm, 100)?;
        trace.record(
            Level::Info,
            Stage::Benchmark,
            input,
            "warmup complete",
            json!({"iterations":100,"elapsed_ns":warmup_ns}),
        )?;
        let elapsed_ns = batch(&wasm, iterations)?;
        trace.record(Level::Info, Stage::Benchmark, input, "preparation batch complete", json!({"iterations":iterations,"elapsed_ns":elapsed_ns,"expected_result":expected,"instrumentation":"none","profile":"release","includes_module_drop":true,"input_parsing_included":false}))?;
        trace.finish()?;
        Ok(())
    }
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    runner::run()
}

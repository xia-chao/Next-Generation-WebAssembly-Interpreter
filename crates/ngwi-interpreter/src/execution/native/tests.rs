/*!
验证原生执行的输出、trap、fuel 和栈限额。
*/
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
mod observed {
    use crate::{Limits, Module, Value};
    use std::fmt::Write;

    #[test]
    fn native_should_preserve_observed_instruction_boundaries(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let fixture: serde_json::Value =
            serde_json::from_str(include_str!("fixtures/observed.json"))?;
        let cases = fixture["cases"].as_array().ok_or("missing cases")?;
        let mut text = String::new();
        for case in cases {
            let id = case["id"].as_str().ok_or("missing id")?;
            let source = fixture["programs"][case["program"].as_str().ok_or("missing program")?]
                .as_str()
                .ok_or("missing source")?;
            let wasm = wat::parse_str(source)?;
            let module = Module::load(&wasm)?;
            let native = module
                .compile_native("run", 262144)?
                .ok_or("observed native function rejected")?;
            let args = case["args"]
                .as_array()
                .ok_or("missing arguments")?
                .iter()
                .map(|v| Ok(Value::I32(i32::try_from(v.as_i64().ok_or("argument")?)?)))
                .collect::<Result<Vec<_>, Box<dyn std::error::Error>>>()?;
            let limits = Limits {
                fuel: case["fuel"].as_u64().ok_or("fuel")?,
                max_call_depth: 64,
                max_stack_values: usize::try_from(case["stack"].as_u64().ok_or("stack")?)?,
            };
            let state = native.invoke_state(&args, limits)?;
            assert_eq!(
                state.remaining_fuel,
                case["remaining_fuel"].as_u64().ok_or("remaining fuel")?,
                "{id}"
            );
            text.clear();
            match native.invoke(&args, limits) {
                Ok(values) => {
                    assert_eq!(case["actual"]["status"], "returned", "{id}");
                    write!(&mut text, "{values:?}")?;
                    assert_eq!(
                        Some(text.as_str()),
                        case["actual"]["values"].as_str(),
                        "{id}"
                    );
                }
                Err(error) => {
                    assert_eq!(case["actual"]["status"], "error", "{id}");
                    write!(&mut text, "{error}")?;
                    assert_eq!(
                        Some(text.as_str()),
                        case["actual"]["message"].as_str(),
                        "{id}"
                    );
                }
            }
            native.close()?;
        }
        Ok(())
    }

    #[test]
    fn native_should_preserve_observed_extended_integer_control(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let fixture: serde_json::Value =
            serde_json::from_str(include_str!("fixtures/extended.json"))?;
        for case in fixture["cases"].as_array().ok_or("cases")? {
            let wasm = wat::parse_str(case["source"].as_str().ok_or("source")?)?;
            let module = Module::load(&wasm)?;
            let native = module
                .compile_native("run", 262144)?
                .ok_or("observed function rejected")?;
            let args = case["args"]
                .as_array()
                .ok_or("args")?
                .iter()
                .map(|v| Ok(Value::I32(i32::try_from(v.as_i64().ok_or("argument")?)?)))
                .collect::<Result<Vec<_>, Box<dyn std::error::Error>>>()?;
            let limits = Limits {
                fuel: case["fuel"].as_u64().ok_or("fuel")?,
                max_call_depth: 64,
                max_stack_values: usize::try_from(case["stack"].as_u64().ok_or("stack")?)?,
            };
            let state = native.invoke_state(&args, limits)?;
            assert_eq!(
                state.remaining_fuel,
                case["remaining_fuel"].as_u64().ok_or("remaining fuel")?
            );
            let actual = match native.invoke(&args, limits) {
                Ok(values) => {
                    serde_json::json!({"status":"returned","values":format!("{values:?}")})
                }
                Err(error) => serde_json::json!({"status":"error","message":error.to_string()}),
            };
            assert_eq!(actual, case["actual"], "{}", case["id"]);
            native.close()?;
        }
        Ok(())
    }
}

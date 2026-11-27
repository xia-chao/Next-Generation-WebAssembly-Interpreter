/*!
独立控制流语料执行：记录实际返回与失败，覆盖标签参数、结果、分支选择和资源限制。
*/
mod cases {
    use crate::{InterpreterError as Error, Limits, Module, Value};
    use std::fmt::Write;

    #[test]
    fn structured_control_should_match_recorded_cases() -> Result<(), Box<dyn std::error::Error>> {
        let cases: serde_json::Value = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../corpus/control/cases.json"
        )))?;
        let mut actual = String::with_capacity(64);
        for case in cases.as_array().ok_or("expected case list")? {
            let name = case["name"].as_str().ok_or("expected name")?;
            let source = case["wat"].as_str().ok_or("expected WAT")?;
            let module = Module::load(&wat::parse_str(source)?)?;
            let limits = Limits {
                fuel: 2000,
                max_call_depth: 64,
                max_stack_values: 1024,
            };
            let values = module.invoke("run", &[], limits)?;
            actual.clear();
            write!(actual, "{values:?}")?;
            println!(
                "{}",
                serde_json::json!({"case":name,"engine":"ngwi-interpreter","actual":actual})
            );
            assert_eq!(
                actual,
                case["expected"].as_str().ok_or("expected results")?,
                "case: {name}"
            );
        }
        Ok(())
    }

    #[test]
    fn control_should_charge_fuel_and_bound_labels() -> Result<(), Box<dyn std::error::Error>> {
        let limits = Limits {
            fuel: 50,
            max_call_depth: 64,
            max_stack_values: 10,
        };
        let module = Module::load(&wat::parse_str(
            "(module (func (export \"run\") loop br 0 end))",
        )?)?;
        let error = module.invoke("run", &[], limits).unwrap_err();
        println!("{error}");
        assert!(matches!(error, Error::Resource("fuel")));
        let module = Module::load(&wat::parse_str(
            "(module (func (export \"run\") block block block end end end))",
        )?)?;
        let error = module
            .invoke(
                "run",
                &[],
                Limits {
                    max_stack_values: 2,
                    ..limits
                },
            )
            .unwrap_err();
        println!("{error}");
        assert!(matches!(error, Error::Resource("control labels")));
        Ok(())
    }

    #[test]
    fn control_validation_should_reject_invalid_labels_and_types(
    ) -> Result<(), Box<dyn std::error::Error>> {
        for source in [
            "(module (func br 1))",
            "(module (func (result i32) block (result i32) br 0 end))",
            "(module (func i32.const 0 if (result i32) i32.const 1 end drop))",
            "(module (func i32.const 1 i32.const 2 i32.const 0 select (result f32) drop))",
        ] {
            let error = Module::load(&wat::parse_str(source)?).unwrap_err();
            println!("{error}");
            assert!(matches!(error, Error::Validation(_)));
        }
        Ok(())
    }

    #[test]
    fn skipped_traps_and_taken_traps_should_differ() -> Result<(), Box<dyn std::error::Error>> {
        let source = "(module (func (export \"run\") (param i32) (result i32) local.get 0 if (result i32) unreachable else i32.const 42 end))";
        let module = Module::load(&wat::parse_str(source)?)?;
        let limits = Limits {
            fuel: 50,
            max_call_depth: 64,
            max_stack_values: 10,
        };
        let returned = module.invoke("run", &[Value::I32(0)], limits)?;
        println!("{returned:?}");
        assert_eq!(returned, [Value::I32(42)]);
        let error = module.invoke("run", &[Value::I32(1)], limits).unwrap_err();
        println!("{error}");
        assert!(matches!(
            error,
            Error::Trap {
                kind: crate::Trap::Unreachable,
                function: 0,
                ..
            }
        ));
        Ok(())
    }
}

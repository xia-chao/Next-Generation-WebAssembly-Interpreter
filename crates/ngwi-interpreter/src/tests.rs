/*!
直接执行自有核心，验证规范边界、验证拒绝与资源失败；每个阶段只声明实际运行覆盖。
*/
mod cases {
    use crate::{InterpreterError as Error, Limits, Module, Trap, Value};
    use std::fmt::Write;
    use wast as _;

    fn limits() -> Limits {
        Limits {
            fuel: 1000,
            max_call_depth: 64,
            max_stack_values: 1024,
        }
    }
    fn module(text: &str) -> Result<Module, Box<dyn std::error::Error>> {
        Ok(Module::load(&wat::parse_str(text)?)?)
    }
    fn run(body: &str) -> Result<Vec<Value>, Box<dyn std::error::Error>> {
        let module = module(&format!(
            "(module (func (export \"run\") (result i32) {body}))"
        ))?;
        let result = module.invoke("run", &[], limits())?;
        println!(
            "{}",
            serde_json::json!({"engine":"ngwi-interpreter","body":body,"result":format!("{result:?}")})
        );
        Ok(result)
    }
    #[test]
    fn arithmetic_should_wrap_and_mask_shift() -> Result<(), Box<dyn std::error::Error>> {
        assert_eq!(
            run("i32.const 2147483647 i32.const 1 i32.add")?,
            [Value::I32(i32::MIN)]
        );
        assert_eq!(run("i32.const 1 i32.const 33 i32.shl")?, [Value::I32(2)]);
        assert_eq!(
            run("i32.const -1 i32.const 2 i32.div_u")?,
            [Value::I32(i32::MAX)]
        );
        assert_eq!(
            run("i32.const -2147483648 i32.const -1 i32.rem_s")?,
            [Value::I32(0)]
        );
        Ok(())
    }
    #[test]
    fn every_supported_i32_binary_operation_should_follow_numeric_rules(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let mut body = String::with_capacity(64);
        for (op, expected) in [
            ("add", -5),
            ("sub", -11),
            ("mul", -24),
            ("div_s", -2),
            ("div_u", 1431655762),
            ("rem_s", -2),
            ("rem_u", 2),
            ("and", 0),
            ("or", -5),
            ("xor", -5),
            ("shl", -64),
            ("shr_s", -1),
            ("shr_u", 536870911),
            ("rotl", -57),
            ("rotr", 536870911),
            ("eq", 0),
            ("ne", 1),
            ("lt_s", 1),
            ("lt_u", 0),
            ("gt_s", 0),
            ("gt_u", 1),
            ("le_s", 1),
            ("le_u", 0),
            ("ge_s", 0),
            ("ge_u", 1),
        ] {
            body.clear();
            write!(body, "i32.const -8 i32.const 3 i32.{op}")?;
            assert_eq!(run(&body)?, [Value::I32(expected)], "operation: {op}");
        }
        Ok(())
    }
    #[test]
    fn division_should_report_exact_trap_and_location() -> Result<(), Box<dyn std::error::Error>> {
        let mut source = String::with_capacity(128);
        for (body, expected) in [
            (
                "i32.const 1 i32.const 0 i32.div_s",
                Trap::IntegerDivisionByZero,
            ),
            (
                "i32.const -2147483648 i32.const -1 i32.div_s",
                Trap::IntegerOverflow,
            ),
        ] {
            source.clear();
            write!(
                source,
                "(module (func (export \"run\") (result i32) {body}))"
            )?;
            let module = module(&source)?;
            let error = module.invoke("run", &[], limits()).unwrap_err();
            println!("{error}");
            assert!(
                matches!(error, Error::Trap { kind, function: 0, offset } if kind == expected && offset > 8)
            );
        }
        Ok(())
    }
    #[test]
    fn direct_call_should_preserve_parameter_order_and_zero_locals(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let module = module("(module (func $sub (param i32 i32) (result i32) local.get 0 local.get 1 i32.sub) (func (export \"run\") (result i32) (local i32) local.get 0 i32.const 43 i32.const 1 call $sub i32.add))")?;
        assert_eq!(module.invoke("run", &[], limits())?, [Value::I32(42)]);
        Ok(())
    }
    #[test]
    fn local_tee_select_and_return_should_preserve_stack_semantics(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let module = module("(module (func (export \"run\") (result i32) (local i32) i32.const 42 local.tee 0 drop local.get 0 i32.const 9 i32.const 1 select return unreachable))")?;
        assert_eq!(module.invoke("run", &[], limits())?, [Value::I32(42)]);
        Ok(())
    }
    #[test]
    fn scalar_and_multiple_results_should_preserve_values() -> Result<(), Box<dyn std::error::Error>>
    {
        let module = module("(module (func (export \"run\") (result i64 f32 f64) i64.const -7 f32.const -0 f64.const 1.5))")?;
        let result = module.invoke("run", &[], limits())?;
        assert_eq!(result, [Value::I64(-7), Value::F32(-0.0), Value::F64(1.5)]);
        match result[1] {
            Value::F32(value) => assert_eq!(value.to_bits(), (-0.0_f32).to_bits()),
            _ => panic!("expected f32"),
        }
        Ok(())
    }
    #[test]
    fn validation_should_reject_invalid_and_accept_float_and_memory(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let invalid = wat::parse_str("(module (func (result i32)))")?;
        assert!(matches!(Module::load(&invalid), Err(Error::Validation(_))));
        let valid = wat::parse_str(
            "(module (func (export \"run\") (result f64) f64.const 1 f64.const 2 f64.add))",
        )?;
        assert_eq!(
            Module::load(&valid)?.invoke("run", &[], limits())?,
            [Value::F64(3.0)]
        );
        let memory = wat::parse_str("(module (memory 1))")?;
        Module::load(&memory)?.instantiate(limits())?;
        assert!(matches!(
            Module::load(b"not wasm"),
            Err(Error::Validation(_))
        ));
        Ok(())
    }
    #[test]
    fn wrong_arguments_and_missing_export_should_be_named() -> Result<(), Box<dyn std::error::Error>>
    {
        let module =
            module("(module (func (export \"run\") (param i32) (result i32) local.get 0))")?;
        assert!(matches!(
            module.invoke("run", &[Value::F32(1.0)], limits()),
            Err(Error::Signature)
        ));
        assert!(matches!(
            module.invoke("missing", &[], limits()),
            Err(Error::MissingExport(_))
        ));
        Ok(())
    }
    #[test]
    fn fuel_depth_and_stack_limits_should_be_resource_failures(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let module = module("(module (func $recur (export \"run\") call $recur))")?;
        assert!(matches!(
            module.invoke(
                "run",
                &[],
                Limits {
                    fuel: 0,
                    ..limits()
                }
            ),
            Err(Error::Resource("fuel"))
        ));
        assert!(matches!(
            module.invoke(
                "run",
                &[],
                Limits {
                    max_call_depth: 3,
                    ..limits()
                }
            ),
            Err(Error::Resource("call depth"))
        ));
        let module = Module::load(&wat::parse_str(
            "(module (func (export \"run\") (result i32) i32.const 1))",
        )?)?;
        assert!(matches!(
            module.invoke(
                "run",
                &[],
                Limits {
                    max_stack_values: 0,
                    ..limits()
                }
            ),
            Err(Error::Resource("operand values"))
        ));
        Ok(())
    }
}

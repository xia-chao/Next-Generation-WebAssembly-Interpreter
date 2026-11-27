/*!
验证整数循环、读值快照、带值分支及资源和陷阱行为。
*/
mod cases {
    use crate::{Limits, Module, Value};
    use std::fmt::Write;

    #[test]
    fn arithmetic_handlers_preserve_observed_results_and_traps() {
        let cases: serde_json::Value =
            serde_json::from_str(include_str!("fixtures/arithmetic-observed.json")).unwrap();
        let mut source = String::with_capacity(192);
        let mut rendered = String::with_capacity(64);
        for case in cases.as_array().unwrap() {
            let operation = case["operation"].as_str().unwrap();
            source.clear();
            write!(&mut source, "(module (func (export \"run\") (param i32 i32) (result i32) loop (result i32) local.get 0 local.get 1 i32.{operation} end))").unwrap();
            let module = Module::load(&wat::parse_str(&source).unwrap()).unwrap();
            assert!(module.functions[0].register.is_some());
            let args = case["args"]
                .as_array()
                .unwrap()
                .iter()
                .map(|value| Value::I32(i32::try_from(value.as_i64().unwrap()).unwrap()))
                .collect::<Vec<_>>();
            let actual = match module.invoke(
                "run",
                &args,
                Limits {
                    fuel: 100,
                    max_call_depth: 64,
                    max_stack_values: 100,
                },
            ) {
                Ok(values) => {
                    rendered.clear();
                    write!(&mut rendered, "{values:?}").unwrap();
                    serde_json::json!({"status":"returned","values":rendered})
                }
                Err(error) => {
                    rendered.clear();
                    write!(&mut rendered, "{error}").unwrap();
                    serde_json::json!({"status":"error","message":rendered})
                }
            };
            assert_eq!(actual, case["actual"]);
        }
    }

    #[test]
    fn local_operands_preserve_observed_partial_fuel_and_resource_order() {
        let source = "(module (func (export \"run\") (param i32 i32) (result i32) loop (result i32) local.get 0 local.get 1 i32.div_s end))";
        let module = Module::load(&wat::parse_str(source).unwrap()).unwrap();
        for (lhs, rhs, fuel, max_stack_values) in [
            (10, 2, 10, 10),
            (10, 0, 2, 10),
            (10, 0, 3, 10),
            (10, 0, 10, 1),
            (10, 0, 10, 10),
            (i32::MIN, -1, 10, 10),
        ] {
            let actual = module.invoke(
                "run",
                &[Value::I32(lhs), Value::I32(rhs)],
                Limits {
                    fuel,
                    max_call_depth: 64,
                    max_stack_values,
                },
            );
            match (fuel, max_stack_values, rhs) {
                (2 | 3, _, _) => assert!(matches!(
                    actual,
                    Err(crate::InterpreterError::Resource("fuel"))
                )),
                (_, 1, _) => assert!(matches!(
                    actual,
                    Err(crate::InterpreterError::Resource("operand values"))
                )),
                (_, _, 0) => assert!(matches!(
                    actual,
                    Err(crate::InterpreterError::Trap {
                        kind: crate::Trap::IntegerDivisionByZero,
                        function: 0,
                        offset: 41
                    })
                )),
                (_, _, -1) => assert!(matches!(
                    actual,
                    Err(crate::InterpreterError::Trap {
                        kind: crate::Trap::IntegerOverflow,
                        function: 0,
                        offset: 41
                    })
                )),
                _ => assert!(matches!(actual.as_deref(), Ok([Value::I32(5)]))),
            }
        }
    }

    #[test]
    fn fused_pair_preserves_observed_fuel_limit_and_trap_order() {
        let source = "(module (func (export \"run\") (param i32) (result i32) loop (result i32) i32.const 10 local.get 0 i32.div_s end))";
        let module = Module::load(&wat::parse_str(source).unwrap()).unwrap();
        for (argument, fuel, max_stack_values) in [(2, 10, 10), (0, 3, 10), (0, 10, 1), (0, 10, 10)]
        {
            let actual = module.invoke(
                "run",
                &[Value::I32(argument)],
                Limits {
                    fuel,
                    max_call_depth: 64,
                    max_stack_values,
                },
            );
            match (fuel, max_stack_values, argument) {
                (3, _, _) => assert!(matches!(
                    actual,
                    Err(crate::InterpreterError::Resource("fuel"))
                )),
                (_, 1, _) => assert!(matches!(
                    actual,
                    Err(crate::InterpreterError::Resource("operand values"))
                )),
                (_, _, 0) => assert!(matches!(
                    actual,
                    Err(crate::InterpreterError::Trap {
                        kind: crate::Trap::IntegerDivisionByZero,
                        function: 0,
                        offset: 40
                    })
                )),
                _ => assert!(matches!(actual.as_deref(), Ok([Value::I32(5)]))),
            }
        }
    }

    #[test]
    fn register_loop_preserves_observed_alias_and_branch_values() {
        for (source, expected) in [
        ("(module (func (export \"run\") (result i32) (local i32) loop (result i32) i32.const 7 local.tee 0 i32.const 9 local.set 0 end))",7),
        ("(module (func (export \"run\") (result i32) block (result i32) loop i32.const 7 i32.const 9 br 1 end i32.const 0 end))",9),
        ("(module (func (export \"run\") (result i32) loop i32.const 9 return end i32.const 0))",9),
        ("(module (func (export \"run\") (result i32) loop (result i32) i32.const 2147483647 i32.const 1 i32.add end))",i32::MIN),
    ] {
        let module=Module::load(&wat::parse_str(source).unwrap()).unwrap();
        assert!(module.functions[0].register.is_some());
        let actual=module.invoke("run",&[],Limits{fuel:100,max_call_depth:64,max_stack_values:10000}).unwrap();
        assert!(matches!(actual.as_slice(), [Value::I32(value)] if *value==expected));
    }
    }

    #[test]
    fn register_loop_preserves_observed_errors() {
        for (source,fuel,max_stack_values,reason) in [
        ("(module (func (export \"run\") (result i32) loop (result i32) i32.const 1 i32.const 0 i32.div_s end))",100,10000,"integer division by zero in function 0 at byte 39"),
        ("(module (func (export \"run\") (result i32) loop br 0 end i32.const 0))",7,10000,"resource limit exceeded: fuel"),
        ("(module (func (export \"run\") (result i32) loop (result i32) i32.const 1 i32.const 2 i32.add end))",100,1,"resource limit exceeded: operand values"),
        ("(module (func (export \"run\") (result i32) loop (result i32) i32.const 1 end))",100,0,"resource limit exceeded: control labels"),
    ] {
        let module=Module::load(&wat::parse_str(source).unwrap()).unwrap();
        assert!(module.functions[0].register.is_some());
        let error=module.invoke("run",&[],Limits{fuel,max_call_depth:64,max_stack_values}).unwrap_err();
        assert_eq!(error.to_string(),reason);
    }
    }
}

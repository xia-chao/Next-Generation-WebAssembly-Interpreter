/*!
异常对象身份与预算验证独立于指令解码；失败路径保留消费前的实例和操作数状态。
*/
mod cases {
    use crate::{
        reference_types::{ReferenceKind, ReferenceValue},
        store_address::ExceptionAddress,
        store_types::Execution,
        InstanceLimits, InterpreterError as Error, Limits, Module, Trap, Value,
    };
    fn limits() -> Limits {
        Limits {
            fuel: 1000,
            max_call_depth: 32,
            max_stack_values: 100,
        }
    }
    fn module() -> Result<Module, Box<dyn std::error::Error>> {
        Ok(Module::load(&wat::parse_str(
            "(module (tag (param i32)))",
        )?)?)
    }
    #[test]
    fn repeated_throw_reference_preserves_exception_identity(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let module = module()?;
        let mut instance = module.instantiate(limits())?;
        let mut stack = vec![Value::I32(42)];
        let error = Execution {
            store: &mut instance.store,
            instance: instance.id,
        }
        .throw_tag(0, &mut stack, 3, 17);
        let Err(Error::Exception {
            reference,
            tag,
            payload,
        }) = error
        else {
            return Err("expected tag exception".into());
        };
        assert_eq!(reference, 0);
        assert_eq!(tag, 0);
        assert_eq!(payload, [Value::I32(42)]);
        assert!(stack.is_empty());
        assert_eq!(instance.store.exceptions.len(), 1);
        for _ in 0..2 {
            stack.push(Value::Ref(ReferenceValue::Exception(ExceptionAddress {
                store: instance.store.id,
                index: reference,
            })));
            let error = Execution {
                store: &mut instance.store,
                instance: instance.id,
            }
            .throw_reference(&mut stack, 3, 18);
            let Err(Error::Exception {
                reference: again,
                tag,
                payload,
            }) = error
            else {
                return Err("expected reference exception".into());
            };
            assert_eq!(again, reference);
            assert_eq!(tag, 0);
            assert_eq!(payload, [Value::I32(42)]);
            assert!(stack.is_empty());
            assert_eq!(instance.store.exceptions.len(), 1);
        }
        Ok(())
    }
    #[test]
    fn null_throw_reference_is_a_positioned_trap() -> Result<(), Box<dyn std::error::Error>> {
        let module = module()?;
        let mut instance = module.instantiate(limits())?;
        let mut stack = vec![Value::Ref(ReferenceValue::Null(ReferenceKind::Exception))];
        assert!(matches!(
            Execution {
                store: &mut instance.store,
                instance: instance.id
            }
            .throw_reference(&mut stack, 7, 123),
            Err(Error::Trap {
                kind: Trap::NullReference,
                function: 7,
                offset: 123
            })
        ));
        assert!(instance.store.exceptions.is_empty());
        Ok(())
    }
    #[test]
    fn exception_budget_failure_does_not_consume_payload() -> Result<(), Box<dyn std::error::Error>>
    {
        let module = module()?;
        let resources = InstanceLimits {
            max_gc_objects: 0,
            ..InstanceLimits::default()
        };
        let mut instance = module.instantiate_with_limits(limits(), resources)?;
        let mut stack = vec![Value::I32(42)];
        assert!(matches!(
            Execution {
                store: &mut instance.store,
                instance: instance.id
            }
            .throw_tag(0, &mut stack, 0, 10),
            Err(Error::Resource("exception object limit"))
        ));
        assert_eq!(stack, [Value::I32(42)]);
        assert!(instance.store.exceptions.is_empty());
        instance.store.resources.max_gc_objects = 2;
        instance.store.resources.max_gc_values = 0;
        assert!(matches!(
            Execution {
                store: &mut instance.store,
                instance: instance.id
            }
            .throw_tag(0, &mut stack, 0, 10),
            Err(Error::Resource("exception payload limit"))
        ));
        assert_eq!(stack, [Value::I32(42)]);
        assert!(instance.store.exceptions.is_empty());
        Ok(())
    }
    #[test]
    fn payload_type_is_checked_before_allocation() -> Result<(), Box<dyn std::error::Error>> {
        let module = module()?;
        let mut instance = module.instantiate(limits())?;
        let mut stack = vec![Value::I64(42)];
        assert!(matches!(
            Execution {
                store: &mut instance.store,
                instance: instance.id
            }
            .throw_tag(0, &mut stack, 0, 10),
            Err(Error::Invariant("exception payload type"))
        ));
        assert_eq!(stack, [Value::I64(42)]);
        assert!(instance.store.exceptions.is_empty());
        Ok(())
    }
}

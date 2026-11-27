/*!
实例、宿主边界和尾调用的真实执行验证；跨调用状态与失败副作用直接从同一实例读回。
*/
mod cases {
    use crate::{
        HostError, HostFunctions, InstanceLimits, InterpreterError as Error, Limits, Module, Trap,
        Value,
    };
    fn limits() -> Limits {
        Limits {
            fuel: 100_000,
            max_call_depth: 32,
            max_stack_values: 1000,
        }
    }
    fn module(text: &str) -> Result<Module, Box<dyn std::error::Error>> {
        Ok(Module::load(&wat::parse_str(text)?)?)
    }
    #[test]
    fn start_runs_once_per_instance_and_globals_persist() -> Result<(), Box<dyn std::error::Error>>
    {
        let module = module(
            r#"(module
        (global $counter (export "counter") (mut i32) (i32.const 7))
        (func $start i32.const 8 global.set $counter) (start $start)
        (func (export "run") (result i32)
            global.get $counter global.get $counter i32.const 1 i32.add global.set $counter))"#,
        )?;
        let mut first = module.instantiate(limits())?;
        assert_eq!(first.invoke("run", &[], limits())?, [Value::I32(8)]);
        assert_eq!(first.invoke("run", &[], limits())?, [Value::I32(9)]);
        assert_eq!(first.exported_global("counter")?, Value::I32(10));
        let mut second = module.instantiate(limits())?;
        assert_eq!(second.invoke("run", &[], limits())?, [Value::I32(8)]);
        println!(
            "{}",
            serde_json::json!({"case":"persistent_global_start","first_results":[8,9],"first_global":format!("{:?}",first.exported_global("counter")?),"second_global":format!("{:?}",second.exported_global("counter")?)})
        );
        Ok(())
    }
    #[test]
    fn memory_isolated_per_instance_and_persists_between_invocations(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let module = module(
            r#"(module (memory (export "memory") 1) (data (i32.const 0) "\07")
      (func (export "run") (result i32)
       i32.const 0 i32.load8_u i32.const 0 i32.const 9 i32.store8))"#,
        )?;
        let mut first = module.instantiate(limits())?;
        let mut second = module.instantiate(limits())?;
        assert_eq!(first.invoke("run", &[], limits())?, [Value::I32(7)]);
        assert_eq!(first.invoke("run", &[], limits())?, [Value::I32(9)]);
        assert_eq!(second.exported_memory("memory")?.first(), Some(&7));
        assert_eq!(second.invoke("run", &[], limits())?, [Value::I32(7)]);
        println!(
            "{}",
            serde_json::json!({"case":"persistent_memory_isolation","first_byte":first.exported_memory("memory")?.first(),"second_byte":second.exported_memory("memory")?.first()})
        );
        Ok(())
    }
    #[test]
    fn active_data_oob_and_total_memory_budget_are_named_failures(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let oob = module(r#"(module (memory 1) (data (i32.const 65535) "\01\02"))"#)?;
        assert!(matches!(
            oob.instantiate(limits()),
            Err(Error::Instantiation(Trap::MemoryOutOfBounds))
        ));
        let multiple = module("(module (memory 1) (memory 1))")?;
        let resources = InstanceLimits {
            max_memory_bytes: 65536,
            ..InstanceLimits::default()
        };
        assert!(matches!(
            multiple.instantiate_with_limits(limits(), resources),
            Err(Error::Resource("memory bytes"))
        ));
        let resources = InstanceLimits {
            max_memory_bytes: 131072,
            ..InstanceLimits::default()
        };
        assert_eq!(
            multiple
                .instantiate_with_limits(limits(), resources)?
                .store
                .memories
                .len(),
            2
        );
        Ok(())
    }
    #[test]
    fn vector_store_oob_preserves_memory_and_real_trap_position(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let module = module(
            r#"(module (memory (export "memory") 1)
       (func (export "bad") i32.const 65528 v128.const i8x16 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 v128.store))"#,
        )?;
        let mut instance = module.instantiate(limits())?;
        let failure = instance.invoke("bad", &[], limits());
        let Err(Error::Trap {
            kind: Trap::MemoryOutOfBounds,
            function,
            offset,
        }) = failure
        else {
            return Err("expected vector store trap".into());
        };
        assert_eq!(function, 0);
        assert!(offset > 0);
        assert_eq!(&instance.exported_memory("memory")?[65528..], &[0; 8]);
        println!(
            "{}",
            serde_json::json!({"case":"vector_store_oob_no_partial_write","function":function,"offset":offset,"last_bytes":&instance.exported_memory("memory")?[65528..]})
        );
        Ok(())
    }
    fn double(arguments: &[Value]) -> Result<Vec<Value>, HostError> {
        let [Value::I32(value)] = arguments else {
            return Err(HostError::WrongArguments);
        };
        Ok(vec![Value::I32(value.wrapping_mul(2))])
    }
    fn wrong_result(_arguments: &[Value]) -> Result<Vec<Value>, HostError> {
        Ok(vec![Value::I64(42)])
    }
    fn reject(_arguments: &[Value]) -> Result<Vec<Value>, HostError> {
        Err(HostError::Rejected("fixture rejection"))
    }
    #[test]
    fn host_callbacks_enforce_arguments_results_and_named_failure(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let module = module(
            r#"(module (import "host" "callback" (func $callback (param i32) (result i32)))
      (func (export "run") (param i32) (result i32) local.get 0 call $callback))"#,
        )?;
        let mut hosts = HostFunctions::new();
        hosts.define(
            "host",
            "callback",
            vec![crate::ValueType::I32],
            vec![crate::ValueType::I32],
            double,
        )?;
        let mut instance =
            module.instantiate_with_imports(limits(), InstanceLimits::default(), &hosts)?;
        assert_eq!(
            instance.invoke("run", &[Value::I32(21)], limits())?,
            [Value::I32(42)]
        );
        assert!(matches!(
            instance.invoke("run", &[Value::I64(21)], limits()),
            Err(Error::Signature)
        ));
        let function = hosts
            .resolve("host", "callback")
            .ok_or("missing fixture callback")?;
        assert_eq!(
            HostFunctions::invoke(function, &[Value::I64(21)]),
            Err(HostError::WrongArguments)
        );
        let mut hosts = HostFunctions::new();
        hosts.define(
            "host",
            "callback",
            vec![crate::ValueType::I32],
            vec![crate::ValueType::I32],
            wrong_result,
        )?;
        let mut instance =
            module.instantiate_with_imports(limits(), InstanceLimits::default(), &hosts)?;
        assert!(matches!(
            instance.invoke("run", &[Value::I32(21)], limits()),
            Err(Error::Host(HostError::WrongResults))
        ));
        let mut hosts = HostFunctions::new();
        hosts.define(
            "host",
            "callback",
            vec![crate::ValueType::I32],
            vec![crate::ValueType::I32],
            reject,
        )?;
        let mut instance =
            module.instantiate_with_imports(limits(), InstanceLimits::default(), &hosts)?;
        assert!(matches!(
            instance.invoke("run", &[Value::I32(21)], limits()),
            Err(Error::Host(HostError::Rejected("fixture rejection")))
        ));
        println!(
            "{}",
            serde_json::json!({"case":"host_contract","success":42,"wrong_arguments":"WrongArguments","wrong_results":"WrongResults","rejection":"fixture rejection"})
        );
        Ok(())
    }
    #[test]
    fn tail_recursion_does_not_consume_call_depth() -> Result<(), Box<dyn std::error::Error>> {
        let module = module(
            r#"(module
      (func $recur (param i32) (result i32)
       local.get 0 i32.eqz
       if (result i32) i32.const 42
       else local.get 0 i32.const 1 i32.sub return_call $recur end)
      (func (export "run") (result i32) i32.const 1000 return_call $recur))"#,
        )?;
        let limits = Limits {
            max_call_depth: 2,
            ..limits()
        };
        let result = module.invoke("run", &[], limits)?;
        assert_eq!(result, [Value::I32(42)]);
        println!(
            "{}",
            serde_json::json!({"case":"tail_recursion","iterations":1000,"max_call_depth":2,"result":format!("{result:?}")})
        );
        Ok(())
    }
    #[test]
    fn exited_try_does_not_catch_tail_callee_exception() -> Result<(), Box<dyn std::error::Error>> {
        let module = module(
            r#"(module (tag $error (param i32))
       (func $raise (result i32) i32.const 42 throw $error)
       (func (export "run") (result i32)
         block $caught (result i32)
           try_table (catch $error $caught) return_call $raise end
           i32.const 0
         end))"#,
        )?;
        let failure = module.invoke("run", &[], limits());
        let Err(Error::Exception { tag, payload, .. }) = failure else {
            return Err("tail exception was incorrectly caught".into());
        };
        assert_eq!(tag, 0);
        assert_eq!(payload, [Value::I32(42)]);
        println!(
            "{}",
            serde_json::json!({"case":"tail_exception_exits_try","tag":tag,"payload":format!("{payload:?}")})
        );
        Ok(())
    }

    #[test]
    fn ordinary_recursion_uses_explicit_frames_and_enforces_depth(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let module = module(
            r#"(module
      (func $recur (param i32) (result i32)
        local.get 0 i32.eqz
        if (result i32) i32.const 0
        else local.get 0 i32.const 1 i32.sub call $recur end)
      (func (export "run") (result i32) i32.const 1000 call $recur))"#,
        )?;
        let deep = Limits {
            max_call_depth: 1024,
            ..limits()
        };
        let result = module.invoke("run", &[], deep)?;
        assert_eq!(result, [Value::I32(0)]);
        let shallow = Limits {
            max_call_depth: 10,
            ..limits()
        };
        let failure = module.invoke("run", &[], shallow);
        let Err(Error::Resource(reason)) = failure else {
            return Err("expected explicit call depth limit".into());
        };
        assert_eq!(reason, "call depth");
        println!(
            "{}",
            serde_json::json!({"case":"ordinary_recursion_explicit_frames","iterations":1000,"successful_max_call_depth":1024,"result":format!("{result:?}"),"limited_max_call_depth":10,"limited_result":reason})
        );
        Ok(())
    }
}

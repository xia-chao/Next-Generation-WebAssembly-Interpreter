/*!
数组段来源越界回归保留真实 trap 位置；同时失败的输入验证空引用和目标范围的优先级。
*/
mod cases {
    use crate::{InterpreterError as Error, Limits, Module, Trap, Value};
    fn limits() -> Limits {
        Limits {
            fuel: 1000,
            max_call_depth: 16,
            max_stack_values: 100,
        }
    }
    fn module(text: &str) -> Result<Module, Box<dyn std::error::Error>> {
        Ok(Module::load(&wat::parse_str(text)?)?)
    }
    fn actual_trap(result: Result<Vec<Value>, Error>) -> Result<Trap, Box<dyn std::error::Error>> {
        let Err(Error::Trap {
            kind,
            function,
            offset,
        }) = result
        else {
            return Err("expected positioned trap".into());
        };
        assert!(offset > 0);
        println!(
            "{}",
            serde_json::json!({"case":"gc_source_bounds","kind":format!("{kind:?}"),"function":function,"offset":offset})
        );
        Ok(kind)
    }
    #[test]
    fn data_source_oob_is_memory_trap() -> Result<(), Box<dyn std::error::Error>> {
        let module = module(
            r#"(module (type $array (array (mut i32))) (data "\01\02\03\04")
      (func (export "run") (result i32) i32.const 1 i32.const 1 array.new_data $array 0 array.len))"#,
        )?;
        assert_eq!(
            actual_trap(module.invoke("run", &[], limits()))?,
            Trap::MemoryOutOfBounds
        );
        Ok(())
    }
    #[test]
    fn element_source_oob_is_table_trap() -> Result<(), Box<dyn std::error::Error>> {
        let module = module(
            r#"(module (type $array (array (mut funcref))) (func $f) (elem funcref (ref.func $f))
      (func (export "run") (result i32) i32.const 1 i32.const 1 array.new_elem $array 0 array.len))"#,
        )?;
        assert_eq!(
            actual_trap(module.invoke("run", &[], limits()))?,
            Trap::TableOutOfBounds
        );
        Ok(())
    }
    #[test]
    fn data_init_null_target_and_source_checks_keep_priority_and_no_partial_write(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let module = module(
            r#"(module (type $array (array (mut i32))) (data "\01\02\03\04")
      (global $value (ref $array) (array.new_default $array (i32.const 1)))
      (func (export "source") global.get $value i32.const 0 i32.const 1 i32.const 1 array.init_data $array 0)
      (func (export "both") global.get $value i32.const 1 i32.const 1 i32.const 1 array.init_data $array 0)
      (func (export "null") ref.null $array i32.const 1 i32.const 1 i32.const 1 array.init_data $array 0)
      (func (export "peek") (result i32) global.get $value i32.const 0 array.get $array))"#,
        )?;
        let mut instance = module.instantiate(limits())?;
        assert_eq!(
            actual_trap(instance.invoke("source", &[], limits()))?,
            Trap::MemoryOutOfBounds
        );
        assert_eq!(
            actual_trap(instance.invoke("both", &[], limits()))?,
            Trap::ArrayOutOfBounds
        );
        assert_eq!(
            actual_trap(instance.invoke("null", &[], limits()))?,
            Trap::NullReference
        );
        let result = instance.invoke("peek", &[], limits())?;
        assert_eq!(result, [Value::I32(0)]);
        println!(
            "{}",
            serde_json::json!({"case":"gc_source_failure_no_partial_write","value":format!("{result:?}")})
        );
        Ok(())
    }
    #[test]
    fn element_init_null_target_and_source_checks_keep_priority(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let module = module(
            r#"(module (type $array (array (mut funcref))) (func $f) (elem funcref (ref.func $f))
      (global $value (ref $array) (array.new_default $array (i32.const 1)))
      (func (export "source") global.get $value i32.const 0 i32.const 1 i32.const 1 array.init_elem $array 0)
      (func (export "both") global.get $value i32.const 1 i32.const 1 i32.const 1 array.init_elem $array 0)
      (func (export "null") ref.null $array i32.const 1 i32.const 1 i32.const 1 array.init_elem $array 0)
      (func (export "peek") (result i32) global.get $value i32.const 0 array.get $array ref.is_null))"#,
        )?;
        let mut instance = module.instantiate(limits())?;
        assert_eq!(
            actual_trap(instance.invoke("source", &[], limits()))?,
            Trap::TableOutOfBounds
        );
        assert_eq!(
            actual_trap(instance.invoke("both", &[], limits()))?,
            Trap::ArrayOutOfBounds
        );
        assert_eq!(
            actual_trap(instance.invoke("null", &[], limits()))?,
            Trap::NullReference
        );
        assert_eq!(instance.invoke("peek", &[], limits())?, [Value::I32(1)]);
        Ok(())
    }
    #[test]
    fn dropped_segment_zero_length_still_checks_source_address(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let module = module(
            r#"(module (type $array (array (mut i32))) (data "\01\02\03\04")
      (func (export "empty") (result i32) data.drop 0 i32.const 0 i32.const 0 array.new_data $array 0 array.len)
      (func (export "bad") (result i32) data.drop 0 i32.const 1 i32.const 0 array.new_data $array 0 array.len))"#,
        )?;
        let mut instance = module.instantiate(limits())?;
        assert_eq!(instance.invoke("empty", &[], limits())?, [Value::I32(0)]);
        assert_eq!(
            actual_trap(instance.invoke("bad", &[], limits()))?,
            Trap::MemoryOutOfBounds
        );
        Ok(())
    }
}

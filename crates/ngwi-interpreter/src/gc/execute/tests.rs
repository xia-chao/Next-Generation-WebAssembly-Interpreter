/*!
解释器执行垃圾回收规范输入，保留真实结果与空引用 trap 的函数和字节位置。
*/
mod cases {

    use crate::{InterpreterError, Limits, Module, Trap, Value};

    fn run(text: &str) -> Result<Vec<Value>, Box<dyn std::error::Error>> {
        let bytes = wat::parse_str(text)?;
        let module = Module::load(&bytes)?;
        Ok(module.invoke(
            "run",
            &[],
            Limits {
                fuel: 1000,
                max_call_depth: 64,
                max_stack_values: 1024,
            },
        )?)
    }

    #[test]
    fn garbage_collected_instructions_execute_real_fixtures(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let cases = [
            (
                "struct_packed",
                include_str!(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/fixtures/gc-struct-packed.wat"
                )),
                -1,
            ),
            (
                "array_overlap",
                include_str!(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/fixtures/gc-array-overlap.wat"
                )),
                3,
            ),
            (
                "i31_sign",
                include_str!(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/fixtures/gc-i31-sign.wat"
                )),
                -1,
            ),
            (
                "extern_roundtrip",
                include_str!(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/fixtures/gc-extern-roundtrip.wat"
                )),
                1,
            ),
            (
                "null_equality",
                include_str!(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/fixtures/gc-null-origin-equality.wat"
                )),
                1,
            ),
            (
                "null_cast",
                include_str!(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/fixtures/gc-null-cast.wat"
                )),
                1,
            ),
            (
                "array_new_data",
                include_str!(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/fixtures/gc-array-new-data.wat"
                )),
                42,
            ),
            (
                "array_init_data",
                include_str!(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/fixtures/gc-array-init-data.wat"
                )),
                42,
            ),
        ];
        for (name, text, expected) in cases {
            let result = run(text)?;
            assert_eq!(result, vec![Value::I32(expected)]);
            println!("gc_execution: case={name} result={result:?}");
        }
        Ok(())
    }

    #[test]
    fn null_array_copy_traps_even_with_zero_length() -> Result<(), Box<dyn std::error::Error>> {
        let error = run(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/fixtures/gc-null-zero-copy.wat"
        )))
        .unwrap_err()
        .downcast::<InterpreterError>()?;
        let InterpreterError::Trap {
            kind,
            function,
            offset,
        } = *error
        else {
            panic!("expected located Wasm trap");
        };
        assert_eq!(kind, Trap::NullReference);
        assert_eq!(function, 0);
        assert!(offset > 0);
        println!("gc_execution: case=null_array_zero_copy trap={kind:?} function={function} offset={offset}");
        Ok(())
    }
}

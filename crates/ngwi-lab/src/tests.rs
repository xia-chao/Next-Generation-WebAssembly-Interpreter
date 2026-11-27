/*!
独立验证参考执行的返回、trap、签名和资源限制。
*/
mod cases {
    use crate::{benchmark, execute, LabError, Outcome, Request};
    fn request() -> Request {
        Request {
            entry: "run".to_owned(),
            args: Vec::new(),
            fuel: 100_000,
        }
    }

    #[test]
    fn execute_should_return_correct_arithmetic_value() -> Result<(), Box<dyn std::error::Error>> {
        let wasm = wat::parse_str(include_str!("../../../corpus/smoke/arithmetic.wat"))?;
        let report = execute(&wasm, request())?;
        assert_eq!(report.samples[0].outcome, Outcome::Returned { value: 42 });
        Ok(())
    }

    #[test]
    fn execute_should_preserve_integer_wrapping() -> Result<(), Box<dyn std::error::Error>> {
        let wasm = wat::parse_str(
        "(module (func (export \"run\") (result i32) i32.const 2147483647 i32.const 1 i32.add))",
    )?;
        let report = execute(&wasm, request())?;
        assert_eq!(
            report.samples[0].outcome,
            Outcome::Returned { value: i32::MIN }
        );
        Ok(())
    }

    #[test]
    fn execute_should_return_loaded_memory_value() -> Result<(), Box<dyn std::error::Error>> {
        let wasm = wat::parse_str(include_str!("../../../corpus/smoke/memory.wat"))?;
        let report = execute(&wasm, request())?;
        assert_eq!(report.samples[0].outcome, Outcome::Returned { value: 42 });
        Ok(())
    }

    #[test]
    fn execute_should_report_memory_bounds_trap() -> Result<(), Box<dyn std::error::Error>> {
        let wasm = wat::parse_str(include_str!("../../../corpus/smoke/out-of-bounds.wat"))?;
        let report = execute(&wasm, request())?;
        assert!(
            matches!(&report.samples[0].outcome, Outcome::Trapped { code, .. } if code == "MemoryOutOfBounds")
        );
        Ok(())
    }

    #[test]
    fn execute_should_report_division_trap() -> Result<(), Box<dyn std::error::Error>> {
        let wasm = wat::parse_str(include_str!("../../../corpus/smoke/divide-by-zero.wat"))?;
        let report = execute(&wasm, request())?;
        assert!(
            matches!(&report.samples[0].outcome, Outcome::Trapped { code, .. } if code == "IntegerDivisionByZero")
        );
        Ok(())
    }

    #[test]
    fn execute_should_bound_infinite_loop_by_fuel() -> Result<(), Box<dyn std::error::Error>> {
        let wasm = wat::parse_str(include_str!("../../../corpus/smoke/infinite-loop.wat"))?;
        let report = execute(&wasm, request())?;
        assert!(
            matches!(&report.samples[0].outcome, Outcome::Trapped { code, .. } if code == "OutOfFuel")
        );
        Ok(())
    }

    #[test]
    fn execute_should_reject_malformed_binary() {
        assert!(matches!(
            execute(b"not wasm", request()),
            Err(LabError::Prepare(_))
        ));
    }

    #[test]
    fn execute_should_reject_float_features() -> Result<(), Box<dyn std::error::Error>> {
        let wasm = wat::parse_str(
            "(module (func (export \"run\") (result i32) f32.const 1 drop i32.const 1))",
        )?;
        assert!(matches!(
            execute(&wasm, request()),
            Err(LabError::Prepare(_))
        ));
        Ok(())
    }

    #[test]
    fn execute_should_reject_wrong_entry_signature() -> Result<(), Box<dyn std::error::Error>> {
        let wasm = wat::parse_str(
            "(module (func (export \"run\") (param i32) (result i32) local.get 0))",
        )?;
        assert!(matches!(
            execute(&wasm, request()),
            Err(LabError::Signature)
        ));
        Ok(())
    }

    #[test]
    fn execute_should_bound_start_function_by_fuel() -> Result<(), Box<dyn std::error::Error>> {
        let wasm = wat::parse_str("(module (func $start (loop $again br $again)) (start $start) (func (export \"run\") (result i32) i32.const 1))")?;
        assert!(matches!(
            execute(&wasm, request()),
            Err(LabError::Instantiate(_))
        ));
        Ok(())
    }

    #[test]
    fn benchmark_should_reset_instance_state_between_samples(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let wasm = wat::parse_str("(module (global $counter (mut i32) (i32.const 0)) (func (export \"run\") (result i32) global.get $counter i32.const 1 i32.add global.set $counter global.get $counter))")?;
        let report = benchmark(&wasm, request(), 3, 2)?;
        assert!(report
            .samples
            .iter()
            .all(|s| s.outcome == Outcome::Returned { value: 1 }));
        Ok(())
    }

    #[test]
    fn benchmark_should_reject_empty_sample_count() -> Result<(), Box<dyn std::error::Error>> {
        let wasm = wat::parse_str(include_str!("../../../corpus/smoke/arithmetic.wat"))?;
        assert!(matches!(
            benchmark(&wasm, request(), 0, 0),
            Err(LabError::Configuration)
        ));
        Ok(())
    }
}

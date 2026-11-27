/*!
验证分层执行的结果与状态；本语料限定本机 macOS AArch64 的 16KiB 映射页。
*/
#[cfg(all(target_os = "macos", target_arch = "aarch64", target_endian = "little"))]
mod observed {
    use crate::{
        execution::adaptive_types::{
            ExecutionTier, TierCompilation, TierOutcome, TierRejection, TierState,
        },
        InterpreterError, Limits, Module, TierPolicy, Trap, Value,
    };
    use serde_json::Value as Json;
    use std::{error::Error, fmt::Write};

    fn number(value: &Json, key: &str) -> Result<usize, Box<dyn Error>> {
        Ok(usize::try_from(
            value[key].as_u64().ok_or("missing numeric fixture field")?,
        )?)
    }
    fn text<'a>(value: &'a Json, key: &str) -> Result<&'a str, Box<dyn Error>> {
        value[key]
            .as_str()
            .ok_or_else(|| "missing textual fixture field".into())
    }
    fn rejection(value: &str) -> Result<TierRejection, Box<dyn Error>> {
        match value {
            "Ineligible" => Ok(TierRejection::Ineligible),
            "CompilationFailed" => Ok(TierRejection::CompilationFailed),
            "CompileAttemptBudget" => Ok(TierRejection::CompileAttemptBudget),
            "ResidentMappingBudget" => Ok(TierRejection::ResidentMappingBudget),
            _ => Err("unknown fixture rejection".into()),
        }
    }
    fn state(value: &str) -> Result<TierState, Box<dyn Error>> {
        match value {
            "Interpreting" => Ok(TierState::Interpreting),
            "Native" => Ok(TierState::Native),
            value => {
                let reason = value
                    .strip_prefix("Rejected(")
                    .and_then(|value| value.strip_suffix(')'))
                    .ok_or("unknown fixture tier state")?;
                Ok(TierState::Rejected(rejection(reason)?))
            }
        }
    }
    fn compilation(value: &str) -> Result<TierCompilation, Box<dyn Error>> {
        match value {
            "NotAttempted" => Ok(TierCompilation::NotAttempted),
            "Published" => Ok(TierCompilation::Published),
            value => {
                let reason = value
                    .strip_prefix("Rejected(")
                    .and_then(|value| value.strip_suffix(')'))
                    .ok_or("unknown fixture compilation state")?;
                Ok(TierCompilation::Rejected(rejection(reason)?))
            }
        }
    }

    #[test]
    fn adaptive_should_preserve_observed_16k_page_scenarios() -> Result<(), Box<dyn Error>> {
        let fixture: Json = serde_json::from_str(include_str!("fixtures/adaptive.json"))?;
        let page = ngwi_native::CompiledFunction::mapping_granularity()?;
        /*
        页大小改变会改变驻留预算的可用资格，不能将本机预算断言假装为跨平台通过。
        不同粒度明确拒绝此固定语料；不省略断言后把测试标成成功。
        */
        if page != number(&fixture, "mapping_granularity")? {
            return Err("observed adaptive fixture requires 16KiB mapping granularity".into());
        }
        let limits = Limits {
            fuel: fixture["limits"]["fuel"].as_u64().ok_or("fuel")?,
            max_call_depth: number(&fixture["limits"], "max_call_depth")?,
            max_stack_values: number(&fixture["limits"], "max_stack_values")?,
        };
        let mut buffer = String::new();
        let mut observations = 0usize;
        for program in fixture["programs"].as_array().ok_or("fixture programs")? {
            let name = text(program, "name")?;
            let wasm = wat::parse_str(text(program, "source")?)?;
            let module = Module::load(&wasm)?;
            let config = &program["policy"];
            let policy = TierPolicy {
                successful_calls_before_compile: config["successful_calls_before_compile"]
                    .as_u64()
                    .ok_or("success threshold")?,
                max_compile_attempts: number(config, "max_compile_attempts")?,
                max_function_code_bytes: number(config, "max_function_code_bytes")?,
                max_resident_mapped_bytes: number(config, "max_resident_mapped_bytes")?,
            };
            let mut instance = module.instantiate_adaptive(limits, policy)?;
            for expected in program["observations"]
                .as_array()
                .ok_or("fixture observations")?
            {
                let call = number(expected, "call")?;
                let export = text(expected, "export")?;
                let arguments = [Value::I32(i32::try_from(
                    expected["argument"].as_i64().ok_or("argument")?,
                )?)];
                let local_limits = Limits {
                    fuel: expected["fuel"].as_u64().ok_or("call fuel")?,
                    ..limits
                };
                let result = instance.invoke(export, &arguments, local_limits);
                buffer.clear();
                match &result {
                    Ok(values) => {
                        assert_eq!(expected["actual"]["status"], "returned", "{name} {call}");
                        write!(&mut buffer, "{values:?}")?;
                        assert_eq!(
                            Some(buffer.as_str()),
                            expected["actual"]["values"].as_str(),
                            "{name} {call}"
                        );
                    }
                    Err(error) => {
                        assert_eq!(expected["actual"]["status"], "error", "{name} {call}");
                        write!(&mut buffer, "{error}")?;
                        assert_eq!(
                            Some(buffer.as_str()),
                            expected["actual"]["message"].as_str(),
                            "{name} {call}"
                        );
                    }
                }
                let snapshot = instance.snapshot();
                let function = instance.function_snapshot(export)?;
                assert_eq!(
                    snapshot.compile_attempts,
                    number(expected, "compile_attempts")?,
                    "{name} {call}"
                );
                assert_eq!(
                    snapshot.interpreted_calls,
                    expected["interpreted_calls"]
                        .as_u64()
                        .ok_or("interpreted calls")?,
                    "{name} {call}"
                );
                assert_eq!(
                    snapshot.native_calls,
                    expected["native_calls"].as_u64().ok_or("native calls")?,
                    "{name} {call}"
                );
                assert_eq!(
                    snapshot.resident_mapped_bytes,
                    number(expected, "mapped_bytes")?,
                    "{name} {call}"
                );
                assert_eq!(
                    snapshot.resident_code_bytes,
                    number(expected, "code_bytes")?,
                    "{name} {call}"
                );
                assert!(
                    snapshot.resident_mapped_bytes <= policy.max_resident_mapped_bytes,
                    "{name} {call}"
                );
                assert_eq!(
                    function.compile_attempts,
                    number(expected, "function_attempts")?,
                    "{name} {call}"
                );
                assert_eq!(
                    function.successful_calls,
                    expected["successes"].as_u64().ok_or("successes")?,
                    "{name} {call}"
                );
                assert_eq!(
                    function.state,
                    state(text(expected, "state")?)?,
                    "{name} {call}"
                );
                let choice = snapshot.last_invocation.ok_or("invocation snapshot")?;
                let expected_choice = &expected["choice_fields"];
                assert_eq!(
                    choice.function,
                    u32::try_from(number(expected_choice, "function")?)?,
                    "{name} {call}"
                );
                assert_eq!(
                    choice.tier,
                    match text(expected_choice, "tier")? {
                        "Interpreter" => ExecutionTier::Interpreter,
                        "Native" => ExecutionTier::Native,
                        _ => return Err("fixture execution tier".into()),
                    },
                    "{name} {call}"
                );
                assert_eq!(
                    choice.compilation,
                    compilation(text(expected_choice, "compilation")?)?,
                    "{name} {call}"
                );
                assert_eq!(
                    choice.outcome,
                    if result.is_ok() {
                        TierOutcome::Returned
                    } else {
                        TierOutcome::Failed
                    },
                    "{name} {call}"
                );
                if name == "promote" {
                    let alias = instance.function_snapshot(if export == "run" {
                        "alias"
                    } else {
                        "run"
                    })?;
                    assert_eq!(function.function, alias.function);
                    assert_eq!(function.successful_calls, alias.successful_calls);
                    assert_eq!(function.compile_attempts, alias.compile_attempts);
                    assert_eq!(function.state, alias.state);
                    if call == 4 {
                        assert!(matches!(result, Err(InterpreterError::Resource("fuel"))));
                        assert_eq!(choice.tier, ExecutionTier::Native);
                        assert_eq!(snapshot.interpreted_calls, 2);
                    }
                }
                if name == "div" && call == 3 {
                    assert!(matches!(
                        result,
                        Err(InterpreterError::Trap {
                            kind: Trap::IntegerDivisionByZero,
                            function: 0,
                            ..
                        })
                    ));
                    assert_eq!(choice.tier, ExecutionTier::Native);
                    assert_eq!(snapshot.interpreted_calls, 2);
                }
                observations = observations
                    .checked_add(1)
                    .ok_or("observation count overflow")?;
            }
            instance.close()?;
        }
        assert_eq!(observations, 66);
        Ok(())
    }
}

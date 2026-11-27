/*!
下一次函数入口达到显式成功次数阈值时尝试同步编译；每次入口只执行一个后端，不重放失败调用。
*/
pub(crate) mod tiering {
    use crate::{
        execution::adaptive_types::{
            AdaptiveInstance, ExecutionTier, FunctionTier, FunctionTierSnapshot, TierCompilation,
            TierInvocation, TierOutcome, TierPolicy, TierRejection, TierSnapshot, TierState,
        },
        types::Export,
        InterpreterError as Error, Limits, Module, Value,
    };

    impl Module {
        /**
        无宿主便捷入口先验证策略再初始化一次，后续原生资格拒绝不会重新初始化或重放副作用。
        */
        pub fn instantiate_adaptive(
            &self,
            limits: Limits,
            policy: TierPolicy,
        ) -> Result<AdaptiveInstance<'_>, Error> {
            if policy.successful_calls_before_compile == 0 {
                return Err(Error::Resource("adaptive success threshold"));
            }
            let mut functions = Vec::new();
            functions
                .try_reserve_exact(self.functions.len())
                .map_err(|_| Error::Resource("adaptive function states"))?;
            for _ in &self.functions {
                functions.push(FunctionTier {
                    successful_calls: 0,
                    interpreted_calls: 0,
                    native_calls: 0,
                    compile_attempts: 0,
                    state: TierState::Interpreting,
                    compiled: None,
                    compilation_error: None,
                });
            }
            let instance = self.instantiate(limits)?;
            Ok(AdaptiveInstance {
                module: self,
                instance,
                policy,
                functions,
                compile_attempts: 0,
                resident_code_bytes: 0,
                resident_mapped_bytes: 0,
                compiled_functions: 0,
                interpreted_calls: 0,
                native_calls: 0,
                last_invocation: None,
            })
        }
    }

    impl<'module> AdaptiveInstance<'module> {
        fn function(&self, export: &str) -> Result<(u32, usize), Error> {
            let export = self
                .module
                .exports
                .get(export)
                .ok_or_else(|| Error::MissingExport(export.to_owned()))?;
            let Export::Function(index) = export else {
                return Err(Error::Signature);
            };
            let index = *index;
            let definition =
                usize::try_from(index).map_err(|_| Error::Resource("adaptive function index"))?;
            if definition >= self.functions.len() {
                return Err(Error::Invariant("adaptive imported function"));
            }
            Ok((index, definition))
        }

        fn reject(
            &mut self,
            index: usize,
            reason: TierRejection,
            error: Option<Error>,
        ) -> Result<TierCompilation, Error> {
            let entry = self
                .functions
                .get_mut(index)
                .ok_or(Error::Invariant("adaptive function state"))?;
            entry.state = TierState::Rejected(reason);
            entry.compilation_error = error;
            Ok(TierCompilation::Rejected(reason))
        }

        fn prepare(&mut self, export: &str, index: usize) -> Result<TierCompilation, Error> {
            let entry = self
                .functions
                .get(index)
                .ok_or(Error::Invariant("adaptive function state"))?;
            if entry.state != TierState::Interpreting
                || entry.successful_calls < self.policy.successful_calls_before_compile
            {
                return Ok(TierCompilation::NotAttempted);
            }
            if self.compile_attempts >= self.policy.max_compile_attempts {
                return self.reject(index, TierRejection::CompileAttemptBudget, None);
            }
            /*
            发布前读取平台的实际固定页粒度，向下取整剩余预算；不以事后拒绝掩盖瞬时超额。
            */
            let remaining = self
                .policy
                .max_resident_mapped_bytes
                .checked_sub(self.resident_mapped_bytes)
                .ok_or(Error::Invariant("adaptive resident budget"))?;
            let page = match ngwi_native::CompiledFunction::mapping_granularity() {
                Ok(page) => page,
                Err(error) => {
                    return self.reject(
                        index,
                        TierRejection::CompilationFailed,
                        Some(Error::Native(error)),
                    )
                }
            };
            let mapped_code_budget = remaining / page * page;
            if mapped_code_budget == 0 {
                return self.reject(index, TierRejection::ResidentMappingBudget, None);
            }
            let budget = self.policy.max_function_code_bytes.min(mapped_code_budget);
            self.compile_attempts = self
                .compile_attempts
                .checked_add(1)
                .ok_or(Error::Resource("adaptive compile attempts"))?;
            let entry = self
                .functions
                .get_mut(index)
                .ok_or(Error::Invariant("adaptive function state"))?;
            entry.compile_attempts = entry
                .compile_attempts
                .checked_add(1)
                .ok_or(Error::Resource("adaptive compile attempts"))?;
            match self.module.compile_native(export, budget) {
                Ok(Some(compiled)) => {
                    let code_bytes = compiled.code_bytes();
                    let mapped_bytes = compiled.mapped_bytes();
                    let code = self
                        .resident_code_bytes
                        .checked_add(code_bytes)
                        .ok_or(Error::Resource("adaptive code bytes"))?;
                    let mapped = self
                        .resident_mapped_bytes
                        .checked_add(mapped_bytes)
                        .ok_or(Error::Resource("adaptive mapped bytes"))?;
                    if code_bytes > budget || mapped_bytes > remaining {
                        self.reject(
                            index,
                            TierRejection::CompilationFailed,
                            Some(Error::Invariant("native mapping exceeded adaptive budget")),
                        )?;
                        compiled.close()?;
                        return Ok(TierCompilation::Rejected(TierRejection::CompilationFailed));
                    }
                    let entry = self
                        .functions
                        .get_mut(index)
                        .ok_or(Error::Invariant("adaptive function state"))?;
                    entry.compiled = Some(compiled);
                    entry.state = TierState::Native;
                    self.resident_code_bytes = code;
                    self.resident_mapped_bytes = mapped;
                    self.compiled_functions = self
                        .compiled_functions
                        .checked_add(1)
                        .ok_or(Error::Resource("adaptive compiled functions"))?;
                    Ok(TierCompilation::Published)
                }
                Ok(None) => self.reject(index, TierRejection::Ineligible, None),
                Err(error) => self.reject(index, TierRejection::CompilationFailed, Some(error)),
            }
        }

        /**
        失败入口不会增加成功次数；已进入原生执行后任何 trap、平台或资源错误直接返回。
        快照计数只包括通过此包装提交的入口，不把阈值称为收益预测器。
        */
        pub fn invoke(
            &mut self,
            export: &str,
            args: &[Value],
            limits: Limits,
        ) -> Result<Vec<Value>, Error> {
            self.last_invocation = None;
            let (function, index) = self.function(export)?;
            let compilation = self.prepare(export, index)?;
            let entry = self
                .functions
                .get(index)
                .ok_or(Error::Invariant("adaptive function state"))?;
            entry
                .successful_calls
                .checked_add(1)
                .ok_or(Error::Resource("adaptive successful calls"))?;
            let tier = if entry.compiled.is_some() {
                ExecutionTier::Native
            } else {
                ExecutionTier::Interpreter
            };
            let result = match tier {
                ExecutionTier::Interpreter => {
                    let calls = self
                        .interpreted_calls
                        .checked_add(1)
                        .ok_or(Error::Resource("adaptive interpreted calls"))?;
                    let entry = self
                        .functions
                        .get_mut(index)
                        .ok_or(Error::Invariant("adaptive function state"))?;
                    entry.interpreted_calls = entry
                        .interpreted_calls
                        .checked_add(1)
                        .ok_or(Error::Resource("adaptive interpreted calls"))?;
                    self.interpreted_calls = calls;
                    self.instance.invoke(export, args, limits)
                }
                ExecutionTier::Native => {
                    let calls = self
                        .native_calls
                        .checked_add(1)
                        .ok_or(Error::Resource("adaptive native calls"))?;
                    let entry = self
                        .functions
                        .get_mut(index)
                        .ok_or(Error::Invariant("adaptive function state"))?;
                    entry.native_calls = entry
                        .native_calls
                        .checked_add(1)
                        .ok_or(Error::Resource("adaptive native calls"))?;
                    self.native_calls = calls;
                    entry
                        .compiled
                        .as_ref()
                        .ok_or(Error::Invariant("adaptive native function"))?
                        .invoke(args, limits)
                }
            };
            if result.is_ok() {
                let entry = self
                    .functions
                    .get_mut(index)
                    .ok_or(Error::Invariant("adaptive function state"))?;
                entry.successful_calls = entry
                    .successful_calls
                    .checked_add(1)
                    .ok_or(Error::Resource("adaptive successful calls"))?;
            }
            self.last_invocation = Some(TierInvocation {
                function,
                tier,
                compilation,
                outcome: if result.is_ok() {
                    TierOutcome::Returned
                } else {
                    TierOutcome::Failed
                },
            });
            result
        }

        pub fn snapshot(&self) -> TierSnapshot {
            TierSnapshot {
                policy: self.policy,
                compile_attempts: self.compile_attempts,
                resident_code_bytes: self.resident_code_bytes,
                resident_mapped_bytes: self.resident_mapped_bytes,
                compiled_functions: self.compiled_functions,
                interpreted_calls: self.interpreted_calls,
                native_calls: self.native_calls,
                last_invocation: self.last_invocation,
            }
        }

        pub fn function_snapshot(&self, export: &str) -> Result<FunctionTierSnapshot<'_>, Error> {
            let (function, index) = self.function(export)?;
            let entry = self
                .functions
                .get(index)
                .ok_or(Error::Invariant("adaptive function state"))?;
            Ok(FunctionTierSnapshot {
                function,
                successful_calls: entry.successful_calls,
                interpreted_calls: entry.interpreted_calls,
                native_calls: entry.native_calls,
                compile_attempts: entry.compile_attempts,
                state: entry.state,
                code_bytes: entry.compiled.as_ref().map_or(0, |code| code.code_bytes()),
                mapped_bytes: entry
                    .compiled
                    .as_ref()
                    .map_or(0, |code| code.mapped_bytes()),
                compilation_error: entry.compilation_error.as_ref(),
            })
        }

        pub fn close(mut self) -> Result<(), Error> {
            for entry in &mut self.functions {
                if let Some(compiled) = entry.compiled.take() {
                    compiled.close()?;
                }
            }
            Ok(())
        }

        pub fn instance(&self) -> &crate::Instance<'module> {
            &self.instance
        }
        pub fn instance_mut(&mut self) -> &mut crate::Instance<'module> {
            &mut self.instance
        }
    }
}

#[cfg(test)]
mod tests;

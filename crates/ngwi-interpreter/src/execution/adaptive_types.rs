/*!
分层策略由调用方显式提供；计数与选择快照只是本包装的执行事实，不声明性能收益。
*/
use crate::{execution::native_types::NativeFunction, Instance, InterpreterError, Module};

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct TierPolicy {
    pub successful_calls_before_compile: u64,
    pub max_compile_attempts: usize,
    pub max_function_code_bytes: usize,
    pub max_resident_mapped_bytes: usize,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum ExecutionTier {
    Interpreter,
    Native,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum TierRejection {
    Ineligible,
    CompilationFailed,
    CompileAttemptBudget,
    ResidentMappingBudget,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum TierState {
    Interpreting,
    Native,
    Rejected(TierRejection),
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum TierCompilation {
    NotAttempted,
    Published,
    Rejected(TierRejection),
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum TierOutcome {
    Returned,
    Failed,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct TierInvocation {
    pub function: u32,
    pub tier: ExecutionTier,
    pub compilation: TierCompilation,
    pub outcome: TierOutcome,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct TierSnapshot {
    pub policy: TierPolicy,
    pub compile_attempts: usize,
    pub resident_code_bytes: usize,
    pub resident_mapped_bytes: usize,
    pub compiled_functions: usize,
    pub interpreted_calls: u64,
    pub native_calls: u64,
    pub last_invocation: Option<TierInvocation>,
}

#[derive(Debug)]
pub struct FunctionTierSnapshot<'state> {
    pub function: u32,
    pub successful_calls: u64,
    pub interpreted_calls: u64,
    pub native_calls: u64,
    pub compile_attempts: usize,
    pub state: TierState,
    pub code_bytes: usize,
    pub mapped_bytes: usize,
    pub compilation_error: Option<&'state InterpreterError>,
}

pub struct AdaptiveInstance<'module> {
    pub(crate) module: &'module Module,
    pub(crate) instance: Instance<'module>,
    pub(crate) policy: TierPolicy,
    pub(crate) functions: Vec<FunctionTier>,
    pub(crate) compile_attempts: usize,
    pub(crate) resident_code_bytes: usize,
    pub(crate) resident_mapped_bytes: usize,
    pub(crate) compiled_functions: usize,
    pub(crate) interpreted_calls: u64,
    pub(crate) native_calls: u64,
    pub(crate) last_invocation: Option<TierInvocation>,
}

pub(crate) struct FunctionTier {
    pub successful_calls: u64,
    pub interpreted_calls: u64,
    pub native_calls: u64,
    pub compile_attempts: usize,
    pub state: TierState,
    pub compiled: Option<NativeFunction>,
    pub compilation_error: Option<InterpreterError>,
}

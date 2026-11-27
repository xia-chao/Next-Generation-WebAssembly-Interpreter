/*!
规范验证、尚未支持、宿主资源策略和规范 trap 分别命名，不将资源耗尽冒充 Wasm trap。
*/
use thiserror::Error;

#[derive(Debug, Copy, Clone, PartialEq, Eq, Error)]
pub enum Trap {
    #[error("unreachable instruction executed")]
    Unreachable,
    #[error("integer division by zero")]
    IntegerDivisionByZero,
    #[error("integer overflow")]
    IntegerOverflow,
    #[error("invalid conversion to integer")]
    InvalidConversionToInteger,
    #[error("memory access out of bounds")]
    MemoryOutOfBounds,
    #[error("table access out of bounds")]
    TableOutOfBounds,
    #[error("array access out of bounds")]
    ArrayOutOfBounds,
    #[error("reference cast failed")]
    CastFailure,
    #[error("null reference")]
    NullReference,
    #[error("indirect call type mismatch")]
    IndirectCallTypeMismatch,
}
#[derive(Debug, Error)]
pub enum InterpreterError {
    #[cfg(feature = "native-jit")]
    #[error("native backend failed: {0}")]
    Native(#[from] ngwi_native::NativeError),
    #[error("address belongs to a different Store")]
    ForeignStore,
    #[error("invalid runtime address: {0}")]
    InvalidAddress(&'static str),
    #[error("uncaught exception {reference} with tag {tag}")]
    Exception {
        reference: u32,
        tag: u32,
        payload: Vec<crate::Value>,
    },
    #[error("module validation failed: {0}")]
    Validation(#[from] wasmparser::BinaryReaderError),
    #[error("unsupported capability {feature}; byte position: {offset:?}")]
    Unsupported {
        feature: &'static str,
        offset: Option<usize>,
    },
    #[error("exported function not found: {0}")]
    MissingExport(String),
    #[error("argument types do not match the function signature")]
    Signature,
    #[error("resource limit exceeded: {0}")]
    Resource(&'static str),
    #[error("{kind} in function {function} at byte {offset}")]
    Trap {
        kind: Trap,
        function: u32,
        offset: usize,
    },
    #[error("validated execution invariant failed: {0}")]
    Invariant(&'static str),
    #[error("module instantiation failed: {0}")]
    Instantiation(Trap),
    #[error("import {module}.{name} could not be linked: {reason}")]
    Link {
        module: String,
        name: String,
        reason: &'static str,
    },
    #[error("host function failed: {0}")]
    Host(#[from] crate::host_error::HostError),
}

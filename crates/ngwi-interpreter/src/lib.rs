/*!
固定 Core 3.0 规范的独立实现；领域目录装配与再导出保持公共契约及内部名称兼容。
*/
mod decoding;
mod error;
mod exception;
mod execution;
mod floating;
mod gc;
mod host;
mod instance;
mod memory;
mod numeric;
mod reference;
mod simd;
mod store;
mod table;
mod types;
mod typing;
mod validation;

pub(crate) use decoding::{
    constant, gc as gc_decode, module as decode, type_decode, type_types as type_decode_types,
};
pub(crate) use exception::types as exception_types;
pub(crate) use execution::control;
pub(crate) use floating::{error as floating_error, types as floating_types};
pub(crate) use gc::{
    error as gc_error, instruction_types as gc_instruction_types, types as gc_types,
};
pub(crate) use host::{error as host_error, types as host_types};
pub(crate) use instance::types as instance_types;
pub(crate) use memory::{bulk_ops as memory_bulk, error as memory_error, types as memory_types};
pub(crate) use numeric::{convert as integer_convert, int64 as numeric64};
pub(crate) use reference::types as reference_types;
pub(crate) use simd::{
    error as simd_error, float as simd_float, integer_ops as simd_integer, lane_ops as simd_lanes,
    memory_ops as simd_memory, types as simd_types,
};
pub(crate) use store::{address as store_address, types as store_types};
pub(crate) use table::{error as table_error, types as table_types};
pub(crate) use typing::types as type_registry_types;

pub use error::{InterpreterError, Trap};
#[cfg(feature = "native-jit")]
pub use execution::native_types::NativeFunction;
pub use host_error::HostError;
pub use host_types::{HostFunction, HostFunctions};
pub use instance_types::{Instance, InstanceLimits};
pub use memory_types::MemoryType;
#[cfg(feature = "native-jit")]
pub use ngwi_native::{Exit as NativeExit, Status as NativeStatus};
pub use reference_types::{ReferenceKind, ReferenceType, ReferenceValue};
pub use store_address::{
    ExceptionAddress, ExternRefAddress, FuncAddress, GcAddress, GlobalAddress, InstanceId,
    MemoryAddress, TableAddress, TagAddress, TypeId,
};
pub use store_types::{ExternAddress, Store};
pub use table_types::TableType;
pub use types::{Limits, Module, Value, ValueType};

#[cfg(test)]
mod tests;

#[cfg(test)]
use ngwi_logger as _;

#[cfg(feature = "native-jit")]
pub use execution::adaptive_types::{
    AdaptiveInstance, ExecutionTier, FunctionTierSnapshot, TierCompilation, TierInvocation,
    TierOutcome, TierPolicy, TierRejection, TierSnapshot, TierState,
};

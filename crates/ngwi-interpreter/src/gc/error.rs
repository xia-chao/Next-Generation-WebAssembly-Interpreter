/*!
垃圾回收对象访问将规范空引用、越界、领域契约违背与宿主资源限制分别命名。
*/
use thiserror::Error;
#[derive(Debug, Copy, Clone, PartialEq, Eq, Error)]
pub enum GcError {
    #[error("null reference accessed")]
    NullReference,
    #[error("garbage-collected object access out of bounds")]
    OutOfBounds,
    #[error("garbage-collected data segment access out of bounds")]
    MemoryOutOfBounds,
    #[error("garbage-collected element segment access out of bounds")]
    TableOutOfBounds,
    #[error("garbage-collected field value type does not match")]
    TypeMismatch,
    #[error("immutable garbage-collected field cannot be changed")]
    ImmutableField,
    #[error("garbage-collected object resource limit exceeded")]
    Resource,
    #[error("garbage-collected object handle is invalid")]
    InvalidObject,
}

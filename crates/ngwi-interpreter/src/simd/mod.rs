/*!
向量运算与向量内存指令领域。
*/
pub(crate) mod dispatch;
pub(crate) mod error;
pub(crate) mod float;
pub(crate) mod integer_ops;
pub(crate) mod lane_ops;
pub(crate) mod memory_ops;
pub(crate) mod types;

pub(crate) use dispatch::execution;

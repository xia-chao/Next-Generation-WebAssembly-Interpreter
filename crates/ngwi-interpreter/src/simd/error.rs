/*!
向量执行不产生规范 trap；内存越界由执行器在完整字节范围上判定。
*/
use thiserror::Error;
#[derive(Debug, Copy, Clone, PartialEq, Eq, Error)]
pub(crate) enum SimdError {
    #[error("invalid SIMD operand or immediate")]
    InvalidOperand,
    #[error("SIMD lane is out of bounds")]
    InvalidLane,
    #[error("SIMD operand stack is empty")]
    StackUnderflow,
}

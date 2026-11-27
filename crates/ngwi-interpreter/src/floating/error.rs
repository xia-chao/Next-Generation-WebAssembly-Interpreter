/*!
浮点执行错误保留 trap 类别，指令位置由调用执行器附加。
*/
use crate::Trap;
use thiserror::Error;
#[derive(Debug, Copy, Clone, PartialEq, Eq, Error)]
pub(crate) enum FloatingError {
    #[error(transparent)]
    Trap(Trap),
    #[error("floating operand type mismatch")]
    InvalidOperand,
}

/*!
内存访问的失败面区分规范越界与解释器内部的操作数类型不符。
*/
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum MemoryAccessError {
    OutOfBounds,
    TypeMismatch,
}

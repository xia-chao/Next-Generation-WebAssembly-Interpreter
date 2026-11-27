/*!
宿主调用的失败面与 Wasm trap 分离，回调拒绝和输入输出契约违背均具名。
*/
use thiserror::Error;
#[derive(Debug, Copy, Clone, PartialEq, Eq, Error)]
pub enum HostError {
    #[error("host function argument types do not match")]
    WrongArguments,
    #[error("host function result types do not match")]
    WrongResults,
    #[error("host function rejected execution: {0}")]
    Rejected(&'static str),
    #[error("host function import is already defined")]
    DuplicateImport,
}

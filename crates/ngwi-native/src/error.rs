/*!
原生编译和平台失败独立于 Wasm trap，调用方必须显式选择回退或报告错误。
*/
#![forbid(unsafe_code)]

#[derive(Debug, thiserror::Error)]
pub enum NativeError {
    #[error("invalid AArch64 encoding: {0}")]
    Encoding(&'static str),
    #[error("invalid native program: {0}")]
    Program(&'static str),
    #[error("native code budget exceeded")]
    Budget,
    #[error("native allocation failed")]
    Allocation,
    #[error("native execution is unavailable on this platform")]
    Unavailable,
    #[error("native platform operation failed: {0}")]
    Platform(#[from] std::io::Error),
    #[error("native argument count does not match")]
    Arguments,
}

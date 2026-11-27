/*!
证据采集失败面；IO、编码与事件格式错误均向调用方显式传播。
*/
use thiserror::Error;

#[derive(Debug, Error)]
pub enum LoggerError {
    #[error("runtime evidence I/O failed: {0}")]
    Io(#[from] std::io::Error),
    #[error("runtime evidence encoding failed: {0}")]
    Encoding(#[from] serde_json::Error),
    #[error("runtime evidence fields must be a JSON object")]
    InvalidFields,
    #[error("runtime evidence sequence overflow")]
    SequenceOverflow,
}

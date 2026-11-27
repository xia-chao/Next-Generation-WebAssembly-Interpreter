/*!
实验室具名失败面；Wasm 执行 trap 作为 Outcome 保留，不混成宿主错误。
*/
use thiserror::Error;

#[derive(Debug, Error)]
pub enum LabError {
    #[error("input I/O failed: {0}")]
    Input(#[from] std::io::Error),
    #[error("input exceeds the 2 MiB limit")]
    InputTooLarge,
    #[error("WAT decoding failed: {0}")]
    Wat(#[from] wat::Error),
    #[error("Wasm validation or translation failed: {0}")]
    Prepare(wasmi::Error),
    #[error("instance creation or start function failed: {0}")]
    Instantiate(wasmi::Error),
    #[error("exported entry function was not found: {0}")]
    MissingEntry(String),
    #[error("entry must accept the supplied i32 arguments and return exactly one i32")]
    Signature,
    #[error("fuel configuration failed: {0}")]
    Fuel(wasmi::Error),
    #[error("fuel must be positive and samples must be in 1..=10000")]
    Configuration,
    #[error("warmup invocation did not return successfully: {0:?}")]
    Warmup(crate::types::Outcome),
    #[error("JSON serialization failed: {0}")]
    Json(#[from] serde_json::Error),
}

impl LabError {
    pub(crate) fn stage(&self) -> &'static str {
        match self {
            Self::Input(_) | Self::InputTooLarge | Self::Wat(_) => "input",
            Self::Prepare(_) => "validation",
            Self::Instantiate(_) | Self::MissingEntry(_) | Self::Signature => "instantiation",
            Self::Fuel(_) | Self::Warmup(_) => "execution",
            Self::Configuration | Self::Json(_) => "benchmark",
        }
    }
}

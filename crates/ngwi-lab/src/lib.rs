/*!
解释器实验室入口；当前仅提供参考引擎执行和证据采集，不代表自研解释器实现。
*/
mod baseline;
mod cli;
mod consts;
mod error;
mod experiment;
mod input;
mod types;

pub use cli::commands::run;
pub use error::LabError;
pub use experiment::sampling::{benchmark, execute};
pub use input::loading::load;
pub use types::{Outcome, Report, Request, Sample};

#[cfg(test)]
mod tests;

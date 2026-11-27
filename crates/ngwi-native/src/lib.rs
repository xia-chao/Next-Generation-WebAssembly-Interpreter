/*!
受限整数叶函数原生编译实验；只有平台边界获授权，生成器与公开契约仍禁止 unsafe。
*/
mod compiler;
mod encoding;
mod error;
mod execute;
#[expect(
    unsafe_code,
    reason = "explicitly authorized isolated native memory and call boundary"
)]
mod platform;
mod types;
mod unary;

pub use error::NativeError;
pub use types::{
    Binary, CompiledFunction, Exit, Operation, Program, Status, Step, Transfer, Unary,
};

#[cfg(test)]
mod tests;

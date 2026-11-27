/*!
纯整数循环的可选寄存器执行领域；不适用的函数保持完整栈解释路径。
*/
#[cfg(feature = "register-interpreter")]
pub(crate) mod arithmetic;
#[cfg(feature = "register-interpreter")]
pub(crate) mod execute;
pub(crate) mod translate;
pub(crate) mod types;

#[cfg(all(test, feature = "register-interpreter"))]
mod tests;

/*!
解释执行、控制标签与函数契约领域。
*/
#[cfg(feature = "native-jit")]
pub(crate) mod adaptive;
#[cfg(feature = "native-jit")]
pub(crate) mod adaptive_types;
pub(crate) mod control;
pub(crate) mod function;
#[cfg(feature = "native-jit")]
pub(crate) mod native;
#[cfg(feature = "native-jit")]
pub(crate) mod native_types;
#[cfg(any(feature = "register-interpreter", feature = "native-jit"))]
pub(crate) mod register;
pub(crate) mod run;

/*!
异常标签与实例异常对象分离；句柄表示同一实例内可重复抛出的异常身份。
*/
use crate::Value;
#[derive(Debug)]
pub(crate) struct TagDefinition {
    pub signature: usize,
}
#[derive(Debug)]
pub(crate) struct ExceptionObject {
    pub tag: u32,
    pub payload: Vec<Value>,
}
#[derive(Debug, Copy, Clone)]
pub(crate) struct ExceptionCatch {
    pub tag: Option<u32>,
    pub with_reference: bool,
    pub depth: u32,
}
#[derive(Debug)]
pub(crate) struct ExceptionHandler {
    pub control: usize,
    pub catches: Vec<ExceptionCatch>,
}

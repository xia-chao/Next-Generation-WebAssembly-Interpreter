/*!
函数索引包含导入前缀，类型索引保留所有递归类型成员的位置。
*/
use crate::{types::Signature, InterpreterError as Error, Module};

impl Module {
    pub(crate) fn signature(&self, index: usize) -> Result<&Signature, Error> {
        self.signatures
            .get(index)
            .and_then(Option::as_ref)
            .ok_or(Error::Invariant("function signature"))
    }
}

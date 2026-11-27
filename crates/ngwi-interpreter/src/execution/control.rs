/*!
标签分支仅搬运目标要求的值；循环保留目标标签，块和函数退出目标标签。
*/
pub(crate) mod labels {
    use crate::{
        types::{ControlKind, Label},
        InterpreterError as Error, Value,
    };

    pub fn transfer(stack: &mut Vec<Value>, base: usize, arity: usize) -> Result<(), Error> {
        let first = stack
            .len()
            .checked_sub(arity)
            .filter(|first| *first >= base)
            .ok_or(Error::Invariant("label values"))?;
        stack.copy_within(first.., base);
        stack.truncate(base + arity);
        Ok(())
    }

    pub fn branch(
        labels: &mut Vec<Label>,
        stack: &mut Vec<Value>,
        depth: u32,
    ) -> Result<usize, Error> {
        let depth = usize::try_from(depth).map_err(|_| Error::Resource("label depth"))?;
        let index = labels
            .len()
            .checked_sub(depth + 1)
            .ok_or(Error::Invariant("branch label"))?;
        let label = *labels.get(index).ok_or(Error::Invariant("branch target"))?;
        transfer(stack, label.base, label.branch_arity)?;
        /*
        循环标签承载参数而非结果，重启时必须保留它；其他目标连同内部标签一起退出。
        */
        labels.truncate(if label.kind == ControlKind::Loop {
            index + 1
        } else {
            index
        });
        Ok(label.branch_pc)
    }
}

#[cfg(test)]
mod tests;

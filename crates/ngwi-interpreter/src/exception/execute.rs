/*!
异常传播保留实例句柄与载荷；捕获目标按验证后的外层标签深度处理，不将 trap 当异常捕获。
*/
use crate::{
    exception_types::ExceptionObject,
    reference_types::ReferenceValue,
    store_address::ExceptionAddress,
    store_types::Execution,
    types::{Function, Label},
    InterpreterError as Error, Trap, Value,
};

impl Execution<'_, '_> {
    pub(crate) fn throw_tag(
        &mut self,
        tag: u32,
        stack: &mut Vec<Value>,
        _function: u32,
        _offset: usize,
    ) -> Result<(), Error> {
        let tag_address = self.tag_address(tag)?;
        self.store.check_store(tag_address.store)?;
        let tag = tag_address.index;
        let signature = &self
            .store
            .tags
            .get(usize::try_from(tag).map_err(|_| Error::Invariant("exception tag index"))?)
            .ok_or(Error::Invariant("exception tag"))?
            .signature;
        if !signature.results.is_empty() {
            return Err(Error::Invariant("exception tag signature results"));
        }
        let first = stack
            .len()
            .checked_sub(signature.params.len())
            .ok_or(Error::Invariant("exception payload stack"))?;
        let values = stack
            .get(first..)
            .ok_or(Error::Invariant("exception payload range"))?;
        if !values
            .iter()
            .zip(&signature.params)
            .all(|(value, expected)| self.store.matches_value(*value, *expected))
        {
            return Err(Error::Invariant("exception payload type"));
        }
        if self.store.exceptions.len() >= self.store.resources.max_gc_objects {
            return Err(Error::Resource("exception object limit"));
        }
        let retained = self
            .store
            .exceptions
            .iter()
            .try_fold(0_usize, |total, object| {
                total.checked_add(object.payload.len())
            })
            .ok_or(Error::Resource("exception payload limit"))?;
        if retained
            .checked_add(values.len())
            .filter(|total| *total <= self.store.resources.max_gc_values)
            .is_none()
        {
            return Err(Error::Resource("exception payload limit"));
        }
        let reference = u32::try_from(self.store.exceptions.len())
            .map_err(|_| Error::Resource("exception identity space"))?;
        /*
        实例对象与传播结果各自持有载荷；在全部可失败分配结束后才消费操作数。
        */
        let mut stored = Vec::new();
        stored
            .try_reserve_exact(values.len())
            .map_err(|_| Error::Resource("exception payload allocation"))?;
        stored.extend_from_slice(values);
        let mut payload = Vec::new();
        payload
            .try_reserve_exact(values.len())
            .map_err(|_| Error::Resource("exception propagation allocation"))?;
        payload.extend_from_slice(values);
        self.store
            .exceptions
            .try_reserve(1)
            .map_err(|_| Error::Resource("exception object allocation"))?;
        self.store.exceptions.push(ExceptionObject {
            tag,
            payload: stored,
        });
        stack.truncate(first);
        Err(Error::Exception {
            reference,
            tag,
            payload,
        })
    }
    pub(crate) fn throw_reference(
        &mut self,
        stack: &mut Vec<Value>,
        function: u32,
        offset: usize,
    ) -> Result<(), Error> {
        let value = stack
            .last()
            .copied()
            .ok_or(Error::Invariant("throw_ref operand"))?;
        let reference = match value {
            Value::Ref(ReferenceValue::Exception(reference)) => reference,
            Value::Ref(ReferenceValue::Null(_)) => {
                return Err(Error::Trap {
                    kind: Trap::NullReference,
                    function,
                    offset,
                })
            }
            _ => return Err(Error::Invariant("throw_ref operand type")),
        };
        self.store.check_store(reference.store)?;
        let reference = reference.index;
        let object = self
            .store
            .exceptions
            .get(
                usize::try_from(reference)
                    .map_err(|_| Error::Invariant("exception reference index"))?,
            )
            .ok_or(Error::Invariant("exception reference"))?;
        let tag = object.tag;
        let mut payload = Vec::new();
        payload
            .try_reserve_exact(object.payload.len())
            .map_err(|_| Error::Resource("exception propagation allocation"))?;
        payload.extend_from_slice(&object.payload);
        stack.truncate(stack.len() - 1);
        Err(Error::Exception {
            reference,
            tag,
            payload,
        })
    }
    pub(crate) fn catch_exception(
        &mut self,
        error: Error,
        function: &Function,
        labels: &mut Vec<Label>,
        stack: &mut Vec<Value>,
    ) -> Result<usize, Error> {
        let Error::Exception {
            reference,
            tag,
            payload,
        } = error
        else {
            return Err(error);
        };
        let mut selected = None;
        for (index, label) in labels.iter().enumerate().rev() {
            let Some(handler) = label.handler else {
                continue;
            };
            let Some(handler) = function.handlers.get(handler) else {
                return Err(Error::Invariant("exception handler index"));
            };
            for catch in &handler.catches {
                let matches = match catch.tag {
                    None => true,
                    Some(local) => self.tag_address(local)?.index == tag,
                };
                if matches {
                    selected = Some((index, label.base, *catch));
                    break;
                }
            }
            if selected.is_some() {
                break;
            }
        }
        let Some((index, base, catch)) = selected else {
            return Err(Error::Exception {
                reference,
                tag,
                payload,
            });
        };
        if base > stack.len() {
            return Err(Error::Invariant("exception handler stack base"));
        }
        let arity = if catch.tag.is_some() {
            payload.len()
        } else {
            0
        };
        let arity = arity
            .checked_add(usize::from(catch.with_reference))
            .ok_or(Error::Resource("exception catch stack"))?;
        stack
            .try_reserve(arity)
            .map_err(|_| Error::Resource("exception catch stack allocation"))?;
        stack.truncate(base);
        /*
        catch_all 仅转移控制；catch_all_ref 只携带引用，不能泄漏标签特定载荷。
        */
        if catch.tag.is_some() {
            stack.extend(payload);
        }
        if catch.with_reference {
            stack.push(Value::Ref(ReferenceValue::Exception(ExceptionAddress {
                store: self.store.id,
                index: reference,
            })));
        }
        labels.truncate(index);
        crate::control::labels::branch(labels, stack, catch.depth)
    }
}
#[cfg(test)]
mod tests;

/*!
宿主注册禁止同名覆盖；调用前后检查完整类型契约，宿主错误不会转换成规范 trap。
*/
use crate::host_error::HostError;
use crate::host_types::{HostFunction, HostFunctions};
use crate::reference_types::{ReferenceKind, ReferenceValue};
use crate::types::{Value, ValueType};

impl HostFunctions {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn define(
        &mut self,
        module: &str,
        name: &str,
        params: Vec<ValueType>,
        results: Vec<ValueType>,
        callback: fn(&[Value]) -> Result<Vec<Value>, HostError>,
    ) -> Result<(), HostError> {
        let functions = self.modules.entry(module.to_owned()).or_default();
        if functions.contains_key(name) {
            return Err(HostError::DuplicateImport);
        }
        functions.insert(
            name.to_owned(),
            HostFunction {
                params,
                results,
                callback,
            },
        );
        Ok(())
    }

    pub fn resolve(&self, module: &str, name: &str) -> Option<&HostFunction> {
        self.modules.get(module)?.get(name)
    }

    fn matches(values: &[Value], types: &[ValueType]) -> bool {
        values.len() == types.len()
            && values.iter().zip(types).all(|(value, ty)| {
                matches!(
                    (value, ty),
                    (Value::I32(_), ValueType::I32)
                        | (Value::I64(_), ValueType::I64)
                        | (Value::F32(_), ValueType::F32)
                        | (Value::F64(_), ValueType::F64)
                        | (Value::V128(_), ValueType::V128)
                ) || match (value, ty) {
                    (Value::Ref(ReferenceValue::Null(_)), ValueType::Ref(expected)) => {
                        expected.nullable
                    }
                    (Value::Ref(ReferenceValue::Function(_)), ValueType::Ref(expected)) => {
                        expected.kind == ReferenceKind::Function
                    }
                    (
                        Value::Ref(
                            ReferenceValue::External(_) | ReferenceValue::WrappedExternal(_),
                        ),
                        ValueType::Ref(expected),
                    ) => expected.kind == ReferenceKind::External,
                    (Value::Ref(ReferenceValue::AnyExternal(_)), ValueType::Ref(expected)) => {
                        expected.kind == ReferenceKind::Any
                    }
                    (Value::Ref(ReferenceValue::I31(_)), ValueType::Ref(expected)) => matches!(
                        expected.kind,
                        ReferenceKind::I31 | ReferenceKind::Eq | ReferenceKind::Any
                    ),
                    (Value::Ref(ReferenceValue::Struct { ty, .. }), ValueType::Ref(expected)) => {
                        matches!(
                            expected.kind,
                            ReferenceKind::Struct | ReferenceKind::Eq | ReferenceKind::Any
                        ) || expected.kind == ReferenceKind::Concrete(*ty)
                    }
                    (Value::Ref(ReferenceValue::Array { ty, .. }), ValueType::Ref(expected)) => {
                        matches!(
                            expected.kind,
                            ReferenceKind::Array | ReferenceKind::Eq | ReferenceKind::Any
                        ) || expected.kind == ReferenceKind::Concrete(*ty)
                    }
                    (Value::Ref(ReferenceValue::Exception(_)), ValueType::Ref(expected)) => {
                        expected.kind == ReferenceKind::Exception
                    }
                    _ => false,
                }
            })
    }

    pub fn invoke(function: &HostFunction, arguments: &[Value]) -> Result<Vec<Value>, HostError> {
        Self::invoke_with(function, arguments, Self::matches)
    }

    pub(crate) fn invoke_with(
        function: &HostFunction,
        arguments: &[Value],
        matches: impl Fn(&[Value], &[ValueType]) -> bool,
    ) -> Result<Vec<Value>, HostError> {
        if !matches(arguments, &function.params) {
            return Err(HostError::WrongArguments);
        }
        let results = (function.callback)(arguments)?;
        if !matches(&results, &function.results) {
            return Err(HostError::WrongResults);
        }
        Ok(results)
    }
}

#[cfg(test)]
mod tests;

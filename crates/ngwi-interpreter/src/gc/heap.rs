/*!
对象分配和批量变更先检查存储契约与资源预算，压缩字段只保留规范指定的低位。
访问器仅供 crate 内经过验证的执行层调用；字段声明来自模块类型表，堆类型子类型关系由执行层验证。
*/
use crate::gc_error::GcError;
use crate::gc_types::{GcField, GcHeap, GcObject, GcStorage};
use crate::reference_types::ReferenceValue;
use crate::types::{Value, ValueType};
use std::ops::Range;

impl GcHeap {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    pub(crate) fn i31(value: i32) -> ReferenceValue {
        ReferenceValue::I31(u32::from_le_bytes(value.to_le_bytes()) & 0x7fff_ffff)
    }

    pub(crate) fn i31_get(value: ReferenceValue, signed: bool) -> Result<i32, GcError> {
        let ReferenceValue::I31(value) = value else {
            return Err(if matches!(value, ReferenceValue::Null(_)) {
                GcError::NullReference
            } else {
                GcError::TypeMismatch
            });
        };
        let value = value & 0x7fff_ffff;
        let bits = if signed && value & 0x4000_0000 != 0 {
            value | 0x8000_0000
        } else {
            value
        };
        Ok(i32::from_le_bytes(bits.to_le_bytes()))
    }

    pub(crate) fn default_value(storage: GcStorage) -> Result<Value, GcError> {
        Ok(match storage {
            GcStorage::I8 | GcStorage::I16 | GcStorage::Value(ValueType::I32) => Value::I32(0),
            GcStorage::Value(ValueType::I64) => Value::I64(0),
            GcStorage::Value(ValueType::F32) => Value::F32(0.0),
            GcStorage::Value(ValueType::F64) => Value::F64(0.0),
            GcStorage::Value(ValueType::V128) => Value::V128([0; 16]),
            GcStorage::Value(ValueType::Ref(ty)) if ty.nullable => {
                Value::Ref(ReferenceValue::Null(ty.kind))
            }
            _ => return Err(GcError::TypeMismatch),
        })
    }

    fn pack(storage: GcStorage, value: Value) -> Result<Value, GcError> {
        Ok(match (storage, value) {
            (GcStorage::I8, Value::I32(value)) => Value::I32(i32::from(value.to_le_bytes()[0])),
            (GcStorage::I16, Value::I32(value)) => {
                let bytes = value.to_le_bytes();
                Value::I32(i32::from(u16::from_le_bytes([bytes[0], bytes[1]])))
            }
            (GcStorage::Value(ValueType::I32), Value::I32(_))
            | (GcStorage::Value(ValueType::I64), Value::I64(_))
            | (GcStorage::Value(ValueType::F32), Value::F32(_))
            | (GcStorage::Value(ValueType::F64), Value::F64(_))
            | (GcStorage::Value(ValueType::V128), Value::V128(_)) => value,
            (GcStorage::Value(ValueType::Ref(ty)), Value::Ref(reference)) => {
                if matches!(reference, ReferenceValue::Null(_)) && !ty.nullable {
                    return Err(GcError::TypeMismatch);
                }
                value
            }
            _ => return Err(GcError::TypeMismatch),
        })
    }

    fn unpack(storage: GcStorage, value: Value, signed: bool) -> Result<Value, GcError> {
        match (storage, value) {
            (GcStorage::I8, Value::I32(value)) => {
                let byte = value.to_le_bytes()[0];
                Ok(Value::I32(if signed {
                    i32::from(i8::from_le_bytes([byte]))
                } else {
                    i32::from(byte)
                }))
            }
            (GcStorage::I16, Value::I32(value)) => {
                let bytes = value.to_le_bytes();
                let bytes = [bytes[0], bytes[1]];
                Ok(Value::I32(if signed {
                    i32::from(i16::from_le_bytes(bytes))
                } else {
                    i32::from(u16::from_le_bytes(bytes))
                }))
            }
            (GcStorage::Value(_), _) => Ok(value),
            _ => Err(GcError::TypeMismatch),
        }
    }

    fn budget(&self, count: usize, max_objects: usize, max_values: usize) -> Result<u32, GcError> {
        if self.objects.len() >= max_objects {
            return Err(GcError::Resource);
        }
        let used = self
            .objects
            .iter()
            .try_fold(0_usize, |total, object| {
                let length = match object {
                    GcObject::Struct { fields, .. } => fields.len(),
                    GcObject::Array { elements, .. } => elements.len(),
                };
                total.checked_add(length)
            })
            .ok_or(GcError::Resource)?;
        if used.checked_add(count).ok_or(GcError::Resource)? > max_values {
            return Err(GcError::Resource);
        }
        u32::try_from(self.objects.len()).map_err(|_| GcError::Resource)
    }

    pub(crate) fn allocate_struct(
        &mut self,
        ty: u32,
        fields: &[GcField],
        values: &[Value],
        max_objects: usize,
        max_values: usize,
    ) -> Result<u32, GcError> {
        if fields.len() != values.len() {
            return Err(GcError::TypeMismatch);
        }
        let address = self.budget(values.len(), max_objects, max_values)?;
        let mut packed = Vec::new();
        packed
            .try_reserve_exact(values.len())
            .map_err(|_| GcError::Resource)?;
        for (field, value) in fields.iter().zip(values) {
            packed.push(Self::pack(field.storage, *value)?);
        }
        self.objects.try_reserve(1).map_err(|_| GcError::Resource)?;
        self.objects.push(GcObject::Struct { ty, fields: packed });
        Ok(address)
    }

    pub(crate) fn allocate_array(
        &mut self,
        ty: u32,
        field: GcField,
        value: Value,
        length: u32,
        max_objects: usize,
        max_values: usize,
    ) -> Result<u32, GcError> {
        let length = usize::try_from(length).map_err(|_| GcError::Resource)?;
        let address = self.budget(length, max_objects, max_values)?;
        let value = Self::pack(field.storage, value)?;
        let mut elements = Vec::new();
        elements
            .try_reserve_exact(length)
            .map_err(|_| GcError::Resource)?;
        elements.resize(length, value);
        self.objects.try_reserve(1).map_err(|_| GcError::Resource)?;
        self.objects.push(GcObject::Array { ty, elements });
        Ok(address)
    }

    pub(crate) fn allocate_array_values(
        &mut self,
        ty: u32,
        field: GcField,
        values: &[Value],
        max_objects: usize,
        max_values: usize,
    ) -> Result<u32, GcError> {
        u32::try_from(values.len()).map_err(|_| GcError::Resource)?;
        let address = self.budget(values.len(), max_objects, max_values)?;
        let mut elements = Vec::new();
        elements
            .try_reserve_exact(values.len())
            .map_err(|_| GcError::Resource)?;
        for value in values {
            elements.push(Self::pack(field.storage, *value)?);
        }
        self.objects.try_reserve(1).map_err(|_| GcError::Resource)?;
        self.objects.push(GcObject::Array { ty, elements });
        Ok(address)
    }

    pub(crate) fn object_type(&self, address: u32) -> Result<u32, GcError> {
        match self.object(address)? {
            GcObject::Struct { ty, .. } | GcObject::Array { ty, .. } => Ok(*ty),
        }
    }

    fn object(&self, address: u32) -> Result<&GcObject, GcError> {
        self.objects
            .get(usize::try_from(address).map_err(|_| GcError::InvalidObject)?)
            .ok_or(GcError::InvalidObject)
    }
    fn object_mut(&mut self, address: u32) -> Result<&mut GcObject, GcError> {
        self.objects
            .get_mut(usize::try_from(address).map_err(|_| GcError::InvalidObject)?)
            .ok_or(GcError::InvalidObject)
    }
    fn index(index: u32) -> Result<usize, GcError> {
        usize::try_from(index).map_err(|_| GcError::OutOfBounds)
    }
    fn range(length: usize, start: u32, count: u32) -> Result<Range<usize>, GcError> {
        let start = Self::index(start)?;
        let end = start
            .checked_add(Self::index(count)?)
            .ok_or(GcError::OutOfBounds)?;
        if end > length {
            return Err(GcError::OutOfBounds);
        }
        Ok(start..end)
    }

    pub(crate) fn struct_get(
        &self,
        address: u32,
        index: u32,
        storage: GcStorage,
        signed: bool,
    ) -> Result<Value, GcError> {
        let GcObject::Struct { fields, .. } = self.object(address)? else {
            return Err(GcError::TypeMismatch);
        };
        Self::unpack(
            storage,
            *fields
                .get(Self::index(index)?)
                .ok_or(GcError::OutOfBounds)?,
            signed,
        )
    }
    pub(crate) fn struct_set(
        &mut self,
        address: u32,
        index: u32,
        field: GcField,
        value: Value,
    ) -> Result<(), GcError> {
        if !field.mutable {
            return Err(GcError::ImmutableField);
        }
        let value = Self::pack(field.storage, value)?;
        let GcObject::Struct { fields, .. } = self.object_mut(address)? else {
            return Err(GcError::TypeMismatch);
        };
        *fields
            .get_mut(Self::index(index)?)
            .ok_or(GcError::OutOfBounds)? = value;
        Ok(())
    }
    pub(crate) fn array_len(&self, address: u32) -> Result<u32, GcError> {
        let GcObject::Array { elements, .. } = self.object(address)? else {
            return Err(GcError::TypeMismatch);
        };
        u32::try_from(elements.len()).map_err(|_| GcError::Resource)
    }
    pub(crate) fn array_get(
        &self,
        address: u32,
        index: u32,
        storage: GcStorage,
        signed: bool,
    ) -> Result<Value, GcError> {
        let GcObject::Array { elements, .. } = self.object(address)? else {
            return Err(GcError::TypeMismatch);
        };
        Self::unpack(
            storage,
            *elements
                .get(Self::index(index)?)
                .ok_or(GcError::OutOfBounds)?,
            signed,
        )
    }
    pub(crate) fn array_set(
        &mut self,
        address: u32,
        index: u32,
        field: GcField,
        value: Value,
    ) -> Result<(), GcError> {
        if !field.mutable {
            return Err(GcError::ImmutableField);
        }
        let value = Self::pack(field.storage, value)?;
        let GcObject::Array { elements, .. } = self.object_mut(address)? else {
            return Err(GcError::TypeMismatch);
        };
        *elements
            .get_mut(Self::index(index)?)
            .ok_or(GcError::OutOfBounds)? = value;
        Ok(())
    }
    pub(crate) fn array_fill(
        &mut self,
        address: u32,
        start: u32,
        length: u32,
        field: GcField,
        value: Value,
    ) -> Result<(), GcError> {
        if !field.mutable {
            return Err(GcError::ImmutableField);
        }
        let value = Self::pack(field.storage, value)?;
        let GcObject::Array { elements, .. } = self.object_mut(address)? else {
            return Err(GcError::TypeMismatch);
        };
        let range = Self::range(elements.len(), start, length)?;
        elements
            .get_mut(range)
            .ok_or(GcError::OutOfBounds)?
            .fill(value);
        Ok(())
    }
    pub(crate) fn array_init(
        &mut self,
        address: u32,
        start: u32,
        values: &[Value],
        field: GcField,
    ) -> Result<(), GcError> {
        if !field.mutable {
            return Err(GcError::ImmutableField);
        }
        let count = u32::try_from(values.len()).map_err(|_| GcError::OutOfBounds)?;
        let GcObject::Array { elements, .. } = self.object_mut(address)? else {
            return Err(GcError::TypeMismatch);
        };
        let range = Self::range(elements.len(), start, count)?;
        let mut packed = Vec::new();
        packed
            .try_reserve_exact(values.len())
            .map_err(|_| GcError::Resource)?;
        for value in values {
            packed.push(Self::pack(field.storage, *value)?);
        }
        elements
            .get_mut(range)
            .ok_or(GcError::OutOfBounds)?
            .copy_from_slice(&packed);
        Ok(())
    }
    pub(crate) fn array_copy(
        &mut self,
        destination: u32,
        source: u32,
        offsets: (u32, u32),
        length: u32,
        fields: (GcField, GcField),
    ) -> Result<(), GcError> {
        let (destination_offset, source_offset) = offsets;
        let (destination_field, source_field) = fields;
        if !destination_field.mutable {
            return Err(GcError::ImmutableField);
        }
        if std::mem::discriminant(&destination_field.storage)
            != std::mem::discriminant(&source_field.storage)
        {
            return Err(GcError::TypeMismatch);
        }
        let destination = Self::index(destination)?;
        let source = Self::index(source)?;
        if destination == source {
            let GcObject::Array { elements, .. } = self
                .objects
                .get_mut(destination)
                .ok_or(GcError::InvalidObject)?
            else {
                return Err(GcError::TypeMismatch);
            };
            let source = Self::range(elements.len(), source_offset, length)?;
            let destination = Self::range(elements.len(), destination_offset, length)?;
            elements.copy_within(source, destination.start);
            return Ok(());
        }
        let (destination, source) = if destination < source {
            let (left, right) = self
                .objects
                .split_at_mut_checked(source)
                .ok_or(GcError::InvalidObject)?;
            (
                left.get_mut(destination).ok_or(GcError::InvalidObject)?,
                right.first().ok_or(GcError::InvalidObject)?,
            )
        } else {
            let (left, right) = self
                .objects
                .split_at_mut_checked(destination)
                .ok_or(GcError::InvalidObject)?;
            (
                right.first_mut().ok_or(GcError::InvalidObject)?,
                left.get(source).ok_or(GcError::InvalidObject)?,
            )
        };
        let GcObject::Array {
            elements: destination,
            ..
        } = destination
        else {
            return Err(GcError::TypeMismatch);
        };
        let GcObject::Array {
            elements: source, ..
        } = source
        else {
            return Err(GcError::TypeMismatch);
        };
        let source_range = Self::range(source.len(), source_offset, length)?;
        let destination_range = Self::range(destination.len(), destination_offset, length)?;
        let source = source.get(source_range).ok_or(GcError::OutOfBounds)?;
        if source
            .iter()
            .any(|value| Self::pack(destination_field.storage, *value).is_err())
        {
            return Err(GcError::TypeMismatch);
        }
        destination
            .get_mut(destination_range)
            .ok_or(GcError::OutOfBounds)?
            .copy_from_slice(source);
        Ok(())
    }
}

#[cfg(test)]
mod tests;

/*!
垃圾回收指令先验证真实引用和模块字段契约；空引用、范围与宿主预算失败保持独立位置证据。
*/
use crate::gc_error::GcError;
use crate::gc_instruction_types::GcInstruction as G;
use crate::gc_types::{GcComposite, GcField, GcHeap, GcStorage};
use crate::reference_types::{ReferenceKind as K, ReferenceType, ReferenceValue as R};
use crate::store_address::{ExternRefAddress, GcAddress};
use crate::store_types::Execution;
use crate::{InterpreterError as Error, Trap, Value, ValueType};

impl<'store, 'module> Execution<'store, 'module> {
    fn gc_error(error: GcError, function: u32, offset: usize) -> Error {
        match error {
            GcError::Resource => Error::Resource("garbage-collected objects and values"),
            GcError::NullReference => Error::Trap {
                kind: Trap::NullReference,
                function,
                offset,
            },
            GcError::OutOfBounds => Error::Trap {
                kind: Trap::ArrayOutOfBounds,
                function,
                offset,
            },
            GcError::MemoryOutOfBounds => Error::Trap {
                kind: Trap::MemoryOutOfBounds,
                function,
                offset,
            },
            GcError::TableOutOfBounds => Error::Trap {
                kind: Trap::TableOutOfBounds,
                function,
                offset,
            },
            _ => Error::Invariant("garbage-collected object execution contract"),
        }
    }
    fn gc_reference(stack: &mut Vec<Value>) -> Result<R, Error> {
        match Self::pop(stack)? {
            Value::Ref(value) => Ok(value),
            _ => Err(Error::Invariant("reference operand")),
        }
    }
    fn gc_u32(stack: &mut Vec<Value>) -> Result<u32, Error> {
        Ok(u32::from_le_bytes(Self::i32(stack)?.to_le_bytes()))
    }
    fn gc_struct_fields(&self, ty: u32) -> Result<&'module [GcField], Error> {
        let index = usize::try_from(ty).map_err(|_| Error::Invariant("struct type index"))?;
        let Some(crate::gc_types::GcType {
            composite: GcComposite::Struct(fields),
            ..
        }) = self.module()?.gc_types.get(index)
        else {
            return Err(Error::Invariant("struct type"));
        };
        Ok(fields)
    }
    fn gc_array_field(&self, ty: u32) -> Result<GcField, Error> {
        let index = usize::try_from(ty).map_err(|_| Error::Invariant("array type index"))?;
        let Some(crate::gc_types::GcType {
            composite: GcComposite::Array(field),
            ..
        }) = self.module()?.gc_types.get(index)
        else {
            return Err(Error::Invariant("array type"));
        };
        Ok(*field)
    }
    fn gc_check_value(&self, storage: GcStorage, value: Value) -> Result<(), Error> {
        let ty = match storage {
            GcStorage::I8 | GcStorage::I16 => ValueType::I32,
            GcStorage::Value(ty) => ty,
        };
        if !self.matches_value(value, ty) {
            return Err(Error::Invariant("garbage-collected field type"));
        }
        Ok(())
    }
    fn gc_address(&self, reference: R, kind: K) -> Result<u32, GcError> {
        if matches!(reference, R::Null(_)) {
            return Err(GcError::NullReference);
        }
        if !self.matches_value(
            Value::Ref(reference),
            ValueType::Ref(ReferenceType {
                nullable: false,
                kind,
            }),
        ) {
            return Err(GcError::TypeMismatch);
        }
        match reference {
            R::Struct { address, .. } | R::Array { address, .. } => {
                if address.store != self.store.id {
                    return Err(GcError::InvalidObject);
                }
                Ok(address.index)
            }
            _ => Err(GcError::TypeMismatch),
        }
    }
    fn gc_data_values(
        &self,
        data: u32,
        source: u32,
        length: u32,
        storage: GcStorage,
    ) -> Result<Vec<Value>, GcError> {
        let index = usize::try_from(data).map_err(|_| GcError::InvalidObject)?;
        let bytes = self
            .record()
            .map_err(|_| GcError::InvalidObject)?
            .data
            .get(index)
            .ok_or(GcError::InvalidObject)?
            .unwrap_or(&[]);
        let width = match storage {
            GcStorage::I8 => 1,
            GcStorage::I16 => 2,
            GcStorage::Value(ValueType::I32 | ValueType::F32) => 4,
            GcStorage::Value(ValueType::I64 | ValueType::F64) => 8,
            GcStorage::Value(ValueType::V128) => 16,
            _ => return Err(GcError::TypeMismatch),
        };
        let count = usize::try_from(length).map_err(|_| GcError::Resource)?;
        let source = usize::try_from(source).map_err(|_| GcError::MemoryOutOfBounds)?;
        let end = source
            .checked_add(count.checked_mul(width).ok_or(GcError::MemoryOutOfBounds)?)
            .ok_or(GcError::MemoryOutOfBounds)?;
        let bytes = bytes.get(source..end).ok_or(GcError::MemoryOutOfBounds)?;
        if count > self.store.resources.max_gc_values {
            return Err(GcError::Resource);
        }
        let mut values = Vec::new();
        values
            .try_reserve_exact(count)
            .map_err(|_| GcError::Resource)?;
        for bytes in bytes.chunks_exact(width) {
            let value = match storage {
                GcStorage::I8 => {
                    Value::I32(i32::from(*bytes.first().ok_or(GcError::MemoryOutOfBounds)?))
                }
                GcStorage::I16 => Value::I32(i32::from(u16::from_le_bytes(
                    bytes.try_into().map_err(|_| GcError::MemoryOutOfBounds)?,
                ))),
                GcStorage::Value(ValueType::I32) => Value::I32(i32::from_le_bytes(
                    bytes.try_into().map_err(|_| GcError::MemoryOutOfBounds)?,
                )),
                GcStorage::Value(ValueType::I64) => Value::I64(i64::from_le_bytes(
                    bytes.try_into().map_err(|_| GcError::MemoryOutOfBounds)?,
                )),
                GcStorage::Value(ValueType::F32) => Value::F32(f32::from_le_bytes(
                    bytes.try_into().map_err(|_| GcError::MemoryOutOfBounds)?,
                )),
                GcStorage::Value(ValueType::F64) => Value::F64(f64::from_le_bytes(
                    bytes.try_into().map_err(|_| GcError::MemoryOutOfBounds)?,
                )),
                GcStorage::Value(ValueType::V128) => {
                    Value::V128(bytes.try_into().map_err(|_| GcError::MemoryOutOfBounds)?)
                }
                _ => return Err(GcError::TypeMismatch),
            };
            values.push(value);
        }
        Ok(values)
    }
    fn gc_element_values(
        &self,
        element: u32,
        source: u32,
        length: u32,
        storage: GcStorage,
    ) -> Result<Vec<Value>, GcError> {
        let index = usize::try_from(element).map_err(|_| GcError::InvalidObject)?;
        let elements = self
            .record()
            .map_err(|_| GcError::InvalidObject)?
            .elements
            .get(index)
            .ok_or(GcError::InvalidObject)?
            .as_deref()
            .unwrap_or(&[]);
        let source = usize::try_from(source).map_err(|_| GcError::TableOutOfBounds)?;
        let length = usize::try_from(length).map_err(|_| GcError::TableOutOfBounds)?;
        let end = source
            .checked_add(length)
            .ok_or(GcError::TableOutOfBounds)?;
        let elements = elements.get(source..end).ok_or(GcError::TableOutOfBounds)?;
        if length > self.store.resources.max_gc_values {
            return Err(GcError::Resource);
        }
        let mut values = Vec::new();
        values
            .try_reserve_exact(length)
            .map_err(|_| GcError::Resource)?;
        for reference in elements {
            let value = Value::Ref(*reference);
            self.gc_check_value(storage, value)
                .map_err(|_| GcError::TypeMismatch)?;
            values.push(value);
        }
        Ok(values)
    }
    fn gc_array_range(&self, address: u32, start: u32, length: u32) -> Result<(), GcError> {
        let size = self.store.heap.array_len(address)?;
        if u64::from(start) + u64::from(length) > u64::from(size) {
            return Err(GcError::OutOfBounds);
        }
        Ok(())
    }
    pub(crate) fn gc_instruction(
        &mut self,
        operation: G,
        stack: &mut Vec<Value>,
        function: u32,
        offset: usize,
    ) -> Result<(), Error> {
        let failure = |error| Self::gc_error(error, function, offset);
        match operation {
            G::StructNew { ty, default } => {
                let fields = self.gc_struct_fields(ty)?;
                if fields.len() > self.store.resources.max_gc_values {
                    return Err(Error::Resource("garbage-collected struct values"));
                }
                let values = if default {
                    let mut values = Vec::new();
                    values
                        .try_reserve_exact(fields.len())
                        .map_err(|_| Error::Resource("garbage-collected struct values"))?;
                    for field in fields {
                        values.push(GcHeap::default_value(field.storage).map_err(failure)?);
                    }
                    values
                } else {
                    let start = stack
                        .len()
                        .checked_sub(fields.len())
                        .ok_or(Error::Invariant("struct constructor operands"))?;
                    stack.split_off(start)
                };
                for (field, value) in fields.iter().zip(&values) {
                    self.gc_check_value(field.storage, *value)?;
                }
                let object_type = self.type_index(ty)?;
                let address = self
                    .store
                    .heap
                    .allocate_struct(
                        object_type,
                        fields,
                        &values,
                        self.store.resources.max_gc_objects,
                        self.store.resources.max_gc_values,
                    )
                    .map_err(failure)?;
                stack.push(Value::Ref(R::Struct {
                    address: GcAddress {
                        store: self.store.id,
                        index: address,
                    },
                    ty: object_type,
                }));
            }
            G::StructGet { ty, field, signed } => {
                let field_index =
                    usize::try_from(field).map_err(|_| Error::Invariant("struct field index"))?;
                let descriptor = *self
                    .gc_struct_fields(ty)?
                    .get(field_index)
                    .ok_or(Error::Invariant("struct field index"))?;
                let reference = Self::gc_reference(stack)?;
                let address = self
                    .gc_address(reference, K::Concrete(ty))
                    .map_err(failure)?;
                stack.push(
                    self.store
                        .heap
                        .struct_get(address, field, descriptor.storage, signed)
                        .map_err(failure)?,
                );
            }
            G::StructSet { ty, field } => {
                let field_index =
                    usize::try_from(field).map_err(|_| Error::Invariant("struct field index"))?;
                let descriptor = *self
                    .gc_struct_fields(ty)?
                    .get(field_index)
                    .ok_or(Error::Invariant("struct field index"))?;
                let value = Self::pop(stack)?;
                self.gc_check_value(descriptor.storage, value)?;
                let reference = Self::gc_reference(stack)?;
                let address = self
                    .gc_address(reference, K::Concrete(ty))
                    .map_err(failure)?;
                self.store
                    .heap
                    .struct_set(address, field, descriptor, value)
                    .map_err(failure)?;
            }
            G::ArrayNew { ty, default } => {
                let descriptor = self.gc_array_field(ty)?;
                let length = Self::gc_u32(stack)?;
                let value = if default {
                    GcHeap::default_value(descriptor.storage).map_err(failure)?
                } else {
                    Self::pop(stack)?
                };
                self.gc_check_value(descriptor.storage, value)?;
                let object_type = self.type_index(ty)?;
                let address = self
                    .store
                    .heap
                    .allocate_array(
                        object_type,
                        descriptor,
                        value,
                        length,
                        self.store.resources.max_gc_objects,
                        self.store.resources.max_gc_values,
                    )
                    .map_err(failure)?;
                stack.push(Value::Ref(R::Array {
                    address: GcAddress {
                        store: self.store.id,
                        index: address,
                    },
                    ty: object_type,
                }));
            }
            G::ArrayNewFixed { ty, length } => {
                let descriptor = self.gc_array_field(ty)?;
                let count = usize::try_from(length).map_err(|_| Error::Resource("array length"))?;
                let start = stack
                    .len()
                    .checked_sub(count)
                    .ok_or(Error::Invariant("array constructor operands"))?;
                let values = stack.split_off(start);
                for value in &values {
                    self.gc_check_value(descriptor.storage, *value)?;
                }
                let object_type = self.type_index(ty)?;
                let address = self
                    .store
                    .heap
                    .allocate_array_values(
                        object_type,
                        descriptor,
                        &values,
                        self.store.resources.max_gc_objects,
                        self.store.resources.max_gc_values,
                    )
                    .map_err(failure)?;
                stack.push(Value::Ref(R::Array {
                    address: GcAddress {
                        store: self.store.id,
                        index: address,
                    },
                    ty: object_type,
                }));
            }
            G::ArrayNewData { ty, data } => {
                let length = Self::gc_u32(stack)?;
                let source = Self::gc_u32(stack)?;
                let descriptor = self.gc_array_field(ty)?;
                let values = self
                    .gc_data_values(data, source, length, descriptor.storage)
                    .map_err(failure)?;
                let object_type = self.type_index(ty)?;
                let address = self
                    .store
                    .heap
                    .allocate_array_values(
                        object_type,
                        descriptor,
                        &values,
                        self.store.resources.max_gc_objects,
                        self.store.resources.max_gc_values,
                    )
                    .map_err(failure)?;
                stack.push(Value::Ref(R::Array {
                    address: GcAddress {
                        store: self.store.id,
                        index: address,
                    },
                    ty: object_type,
                }));
            }
            G::ArrayNewElem { ty, element } => {
                let length = Self::gc_u32(stack)?;
                let source = Self::gc_u32(stack)?;
                let descriptor = self.gc_array_field(ty)?;
                let values = self
                    .gc_element_values(element, source, length, descriptor.storage)
                    .map_err(failure)?;
                let object_type = self.type_index(ty)?;
                let address = self
                    .store
                    .heap
                    .allocate_array_values(
                        object_type,
                        descriptor,
                        &values,
                        self.store.resources.max_gc_objects,
                        self.store.resources.max_gc_values,
                    )
                    .map_err(failure)?;
                stack.push(Value::Ref(R::Array {
                    address: GcAddress {
                        store: self.store.id,
                        index: address,
                    },
                    ty: object_type,
                }));
            }
            G::ArrayGet { ty, signed } => {
                let index = Self::gc_u32(stack)?;
                let reference = Self::gc_reference(stack)?;
                let descriptor = self.gc_array_field(ty)?;
                let address = self
                    .gc_address(reference, K::Concrete(ty))
                    .map_err(failure)?;
                stack.push(
                    self.store
                        .heap
                        .array_get(address, index, descriptor.storage, signed)
                        .map_err(failure)?,
                );
            }
            G::ArraySet { ty } => {
                let value = Self::pop(stack)?;
                let index = Self::gc_u32(stack)?;
                let reference = Self::gc_reference(stack)?;
                let descriptor = self.gc_array_field(ty)?;
                self.gc_check_value(descriptor.storage, value)?;
                let address = self
                    .gc_address(reference, K::Concrete(ty))
                    .map_err(failure)?;
                self.store
                    .heap
                    .array_set(address, index, descriptor, value)
                    .map_err(failure)?;
            }
            G::ArrayLen => {
                let reference = Self::gc_reference(stack)?;
                let address = self.gc_address(reference, K::Array).map_err(failure)?;
                let length = self.store.heap.array_len(address).map_err(failure)?;
                stack.push(Value::I32(i32::from_le_bytes(length.to_le_bytes())));
            }
            G::ArrayFill { ty } => {
                let length = Self::gc_u32(stack)?;
                let value = Self::pop(stack)?;
                let start = Self::gc_u32(stack)?;
                let reference = Self::gc_reference(stack)?;
                let descriptor = self.gc_array_field(ty)?;
                self.gc_check_value(descriptor.storage, value)?;
                let address = self
                    .gc_address(reference, K::Concrete(ty))
                    .map_err(failure)?;
                self.store
                    .heap
                    .array_fill(address, start, length, descriptor, value)
                    .map_err(failure)?;
            }
            G::ArrayCopy {
                destination,
                source,
            } => {
                let length = Self::gc_u32(stack)?;
                let source_offset = Self::gc_u32(stack)?;
                let source_ref = Self::gc_reference(stack)?;
                let destination_offset = Self::gc_u32(stack)?;
                let destination_ref = Self::gc_reference(stack)?;
                let source_address = self
                    .gc_address(source_ref, K::Concrete(source))
                    .map_err(failure)?;
                let destination_address = self
                    .gc_address(destination_ref, K::Concrete(destination))
                    .map_err(failure)?;
                let fields = (
                    self.gc_array_field(destination)?,
                    self.gc_array_field(source)?,
                );
                self.store
                    .heap
                    .array_copy(
                        destination_address,
                        source_address,
                        (destination_offset, source_offset),
                        length,
                        fields,
                    )
                    .map_err(failure)?;
            }
            G::ArrayInitData { ty, data } => {
                let length = Self::gc_u32(stack)?;
                let source = Self::gc_u32(stack)?;
                let destination = Self::gc_u32(stack)?;
                let reference = Self::gc_reference(stack)?;
                let address = self
                    .gc_address(reference, K::Concrete(ty))
                    .map_err(failure)?;
                let descriptor = self.gc_array_field(ty)?;
                self.gc_array_range(address, destination, length)
                    .map_err(failure)?;
                let values = self
                    .gc_data_values(data, source, length, descriptor.storage)
                    .map_err(failure)?;
                self.store
                    .heap
                    .array_init(address, destination, &values, descriptor)
                    .map_err(failure)?;
            }
            G::ArrayInitElem { ty, element } => {
                let length = Self::gc_u32(stack)?;
                let source = Self::gc_u32(stack)?;
                let destination = Self::gc_u32(stack)?;
                let reference = Self::gc_reference(stack)?;
                let address = self
                    .gc_address(reference, K::Concrete(ty))
                    .map_err(failure)?;
                let descriptor = self.gc_array_field(ty)?;
                self.gc_array_range(address, destination, length)
                    .map_err(failure)?;
                let values = self
                    .gc_element_values(element, source, length, descriptor.storage)
                    .map_err(failure)?;
                self.store
                    .heap
                    .array_init(address, destination, &values, descriptor)
                    .map_err(failure)?;
            }
            G::RefTest(ty) => {
                let reference = Self::gc_reference(stack)?;
                let matches = self.matches_value(Value::Ref(reference), ValueType::Ref(ty));
                stack.push(Value::I32(i32::from(matches)));
            }
            G::RefCast(ty) => {
                let reference = Self::gc_reference(stack)?;
                if !self.matches_value(Value::Ref(reference), ValueType::Ref(ty)) {
                    return Err(Error::Trap {
                        kind: Trap::CastFailure,
                        function,
                        offset,
                    });
                }
                stack.push(Value::Ref(reference));
            }
            G::RefEq => {
                let right = Self::gc_reference(stack)?;
                let left = Self::gc_reference(stack)?;
                let equal = if matches!(left, R::Null(_)) && matches!(right, R::Null(_)) {
                    true
                } else {
                    left == right
                };
                stack.push(Value::I32(i32::from(equal)));
            }
            G::RefAsNonNull => {
                let reference = Self::gc_reference(stack)?;
                if matches!(reference, R::Null(_)) {
                    return Err(failure(GcError::NullReference));
                }
                stack.push(Value::Ref(reference));
            }
            G::RefI31 => {
                let value = Self::i32(stack)?;
                stack.push(Value::Ref(GcHeap::i31(value)));
            }
            G::I31Get { signed } => {
                let reference = Self::gc_reference(stack)?;
                stack.push(Value::I32(
                    GcHeap::i31_get(reference, signed).map_err(failure)?,
                ));
            }
            G::AnyConvertExtern => {
                let reference = Self::gc_reference(stack)?;
                let reference = match reference {
                    R::Null(_) => R::Null(K::Any),
                    R::External(value) => R::AnyExternal(value),
                    R::WrappedExternal(address) => {
                        self.store.check_store(address.store)?;
                        *self
                            .store
                            .external_wrappers
                            .get(
                                usize::try_from(address.index)
                                    .map_err(|_| Error::Invariant("external wrapper index"))?,
                            )
                            .ok_or(Error::Invariant("external wrapper index"))?
                    }
                    _ => return Err(Error::Invariant("external reference conversion operand")),
                };
                stack.push(Value::Ref(reference));
            }
            G::ExternConvertAny => {
                let reference = Self::gc_reference(stack)?;
                let reference = match reference {
                    R::Null(_) => R::Null(K::External),
                    R::AnyExternal(value) => R::External(value),
                    R::Struct { .. } | R::Array { .. } | R::I31(_) => {
                        if self.store.reference_kind(reference).is_none() {
                            return Err(Error::InvalidAddress("internal reference"));
                        }
                        let index = if let Some(index) = self
                            .store
                            .external_wrappers
                            .iter()
                            .position(|value| *value == reference)
                        {
                            index
                        } else {
                            if self.store.external_wrappers.len()
                                >= self.store.resources.max_gc_objects
                            {
                                return Err(Error::Resource("external reference wrappers"));
                            }
                            self.store
                                .external_wrappers
                                .try_reserve(1)
                                .map_err(|_| Error::Resource("external reference wrappers"))?;
                            self.store.external_wrappers.push(reference);
                            self.store.external_wrappers.len() - 1
                        };
                        R::WrappedExternal(ExternRefAddress {
                            store: self.store.id,
                            index: u32::try_from(index)
                                .map_err(|_| Error::Resource("external reference wrappers"))?,
                        })
                    }
                    _ => return Err(Error::Invariant("internal reference conversion operand")),
                };
                stack.push(Value::Ref(reference));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;

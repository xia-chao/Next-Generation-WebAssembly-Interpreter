/*!
规范类型解码保持原始模块索引空间，递归组局部索引显式映射，非固定规范类型具名拒绝。
*/
pub(crate) mod decoding {
    use crate::error::InterpreterError as Error;
    use crate::gc_types::{GcComposite, GcField, GcStorage, GcType};
    use crate::reference_types::{ReferenceKind, ReferenceType};
    use crate::store_types::RecGroupDefinition;
    use crate::type_decode_types::TypeDefinitions;
    use crate::types::{Signature, ValueType};
    use wasmparser::{
        AbstractHeapType, CompositeInnerType, FieldType, HeapType, StorageType, TypeSectionReader,
        UnpackedIndex, ValType,
    };

    fn unsupported(feature: &'static str) -> Error {
        Error::Unsupported {
            feature,
            offset: None,
        }
    }

    fn index(index: UnpackedIndex, context: Option<(u32, u32)>) -> Result<u32, Error> {
        match index {
            UnpackedIndex::Module(index) => Ok(index),
            UnpackedIndex::RecGroup(index) => {
                let (base, count) = context.ok_or_else(|| {
                    unsupported("recursive type index outside its recursion group")
                })?;
                if index >= count {
                    return Err(unsupported(
                        "recursive type index outside its recursion group",
                    ));
                }
                base.checked_add(index)
                    .ok_or(Error::Resource("type indices"))
            }
            _ => Err(unsupported(
                "canonical validator type identity in raw module decoding",
            )),
        }
    }

    fn heap(heap: HeapType, context: Option<(u32, u32)>) -> Result<ReferenceKind, Error> {
        match heap {
            HeapType::Concrete(ty) => Ok(ReferenceKind::Concrete(index(ty, context)?)),
            HeapType::Abstract { shared: false, ty } => Ok(match ty {
                AbstractHeapType::Func => ReferenceKind::Function,
                AbstractHeapType::Extern => ReferenceKind::External,
                AbstractHeapType::Any => ReferenceKind::Any,
                AbstractHeapType::Eq => ReferenceKind::Eq,
                AbstractHeapType::I31 => ReferenceKind::I31,
                AbstractHeapType::Struct => ReferenceKind::Struct,
                AbstractHeapType::Array => ReferenceKind::Array,
                AbstractHeapType::None => ReferenceKind::None,
                AbstractHeapType::NoFunc => ReferenceKind::NoFunction,
                AbstractHeapType::NoExtern => ReferenceKind::NoExternal,
                AbstractHeapType::Exn => ReferenceKind::Exception,
                AbstractHeapType::NoExn => ReferenceKind::NoException,
                AbstractHeapType::Cont | AbstractHeapType::NoCont => {
                    return Err(unsupported("continuation heap type"))
                }
            }),
            HeapType::Abstract { shared: true, .. } => Err(unsupported("shared heap type")),
            HeapType::Exact(_) => Err(unsupported("exact descriptor heap type")),
        }
    }

    pub(crate) fn heap_type(heap_type: HeapType) -> Result<ReferenceKind, Error> {
        heap(heap_type, None)
    }

    fn value(value: ValType, context: Option<(u32, u32)>) -> Result<ValueType, Error> {
        Ok(match value {
            ValType::I32 => ValueType::I32,
            ValType::I64 => ValueType::I64,
            ValType::F32 => ValueType::F32,
            ValType::F64 => ValueType::F64,
            ValType::V128 => ValueType::V128,
            ValType::Ref(ty) => ValueType::Ref(ReferenceType {
                nullable: ty.is_nullable(),
                kind: heap(ty.heap_type(), context)?,
            }),
        })
    }

    pub(crate) fn value_type(value_type: ValType) -> Result<ValueType, Error> {
        value(value_type, None)
    }

    fn field(field: FieldType, context: Option<(u32, u32)>) -> Result<GcField, Error> {
        Ok(GcField {
            mutable: field.mutable,
            storage: match field.element_type {
                StorageType::I8 => GcStorage::I8,
                StorageType::I16 => GcStorage::I16,
                StorageType::Val(ty) => GcStorage::Value(value(ty, context)?),
            },
        })
    }

    fn values(values: &[ValType], context: Option<(u32, u32)>) -> Result<Vec<ValueType>, Error> {
        let mut result = Vec::new();
        result
            .try_reserve_exact(values.len())
            .map_err(|_| Error::Resource("type values"))?;
        for item in values {
            result.push(value(*item, context)?);
        }
        Ok(result)
    }

    pub(crate) fn read(reader: TypeSectionReader<'_>) -> Result<TypeDefinitions, Error> {
        let mut definitions = TypeDefinitions {
            types: Vec::new(),
            signatures: Vec::new(),
            rec_groups: Vec::new(),
        };
        for group in reader {
            let group = group?;
            let count = group.types().len();
            let base = u32::try_from(definitions.types.len())
                .map_err(|_| Error::Resource("type indices"))?;
            let size = u32::try_from(count).map_err(|_| Error::Resource("type indices"))?;
            base.checked_add(size)
                .ok_or(Error::Resource("type indices"))?;
            let context = Some((base, size));
            definitions
                .types
                .try_reserve(count)
                .map_err(|_| Error::Resource("module types"))?;
            definitions
                .signatures
                .try_reserve(count)
                .map_err(|_| Error::Resource("module types"))?;
            let mut final_flags = Vec::new();
            final_flags
                .try_reserve_exact(count)
                .map_err(|_| Error::Resource("recursion group"))?;
            for subtype in group.into_types() {
                final_flags.push(subtype.is_final);
                if subtype.supertype_idxs.len() > 1 {
                    return Err(unsupported("multiple type supertypes"));
                }
                let supertype = subtype
                    .supertype_idxs
                    .first()
                    .map(|ty| index(ty.unpack(), context))
                    .transpose()?;
                if subtype.composite_type.shared {
                    return Err(unsupported("shared composite type"));
                }
                if subtype.composite_type.descriptor_idx.is_some()
                    || subtype.composite_type.describes_idx.is_some()
                {
                    return Err(unsupported("custom type descriptor"));
                }
                let (composite, signature) = match subtype.composite_type.inner {
                    CompositeInnerType::Func(function) => {
                        let params = values(function.params(), context)?;
                        let results = values(function.results(), context)?;
                        let signature = Signature { params, results };
                        (GcComposite::Function, Some(signature))
                    }
                    CompositeInnerType::Struct(structure) => {
                        let mut fields = Vec::new();
                        fields
                            .try_reserve_exact(structure.fields.len())
                            .map_err(|_| Error::Resource("struct fields"))?;
                        for item in structure.fields.iter() {
                            fields.push(field(*item, context)?);
                        }
                        (GcComposite::Struct(fields), None)
                    }
                    CompositeInnerType::Array(array) => {
                        (GcComposite::Array(field(array.0, context)?), None)
                    }
                    CompositeInnerType::Cont(_) => {
                        return Err(unsupported("continuation composite type"))
                    }
                };
                definitions.types.push(GcType {
                    supertype,
                    composite,
                });
                definitions.signatures.push(signature);
            }
            definitions
                .rec_groups
                .push(RecGroupDefinition { base, final_flags });
        }
        Ok(definitions)
    }
}

#[cfg(test)]
mod tests;

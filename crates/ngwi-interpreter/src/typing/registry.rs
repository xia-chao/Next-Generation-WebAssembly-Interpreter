/*!
递归组以完整有序结构决定身份，不用模块局部编号或散列结果替代结构相等。
*/
use crate::{
    gc_types::{GcComposite, GcField, GcStorage, GcType},
    reference_types::{ReferenceKind, ReferenceType},
    type_registry_types::{
        CompositeKey, FieldKey, MemberKey, RegisteredGroup, StorageKey, TypeIndex, TypeRegistry,
        ValueKey,
    },
    types::{Module, Signature, ValueType},
    InterpreterError as Error,
};
impl TypeRegistry {
    fn at(map: &[u32], index: u32) -> Result<u32, Error> {
        map.get(usize::try_from(index).map_err(|_| Error::Resource("type index"))?)
            .copied()
            .ok_or(Error::Invariant("unresolved type index"))
    }
    fn key_index(index: u32, base: u32, count: u32, map: &[u32]) -> Result<TypeIndex, Error> {
        let end = base
            .checked_add(count)
            .ok_or(Error::Resource("type indices"))?;
        if index >= base && index < end {
            Ok(TypeIndex::Relative(index - base))
        } else {
            Ok(TypeIndex::Canonical(Self::at(map, index)?))
        }
    }
    fn key_value(value: ValueType, base: u32, count: u32, map: &[u32]) -> Result<ValueKey, Error> {
        if let ValueType::Ref(ReferenceType {
            nullable,
            kind: ReferenceKind::Concrete(index),
        }) = value
        {
            Ok(ValueKey::Reference {
                nullable,
                index: Self::key_index(index, base, count, map)?,
            })
        } else {
            Ok(ValueKey::Plain(value))
        }
    }
    fn key_values(
        values: &[ValueType],
        base: u32,
        count: u32,
        map: &[u32],
    ) -> Result<Vec<ValueKey>, Error> {
        values
            .iter()
            .map(|value| Self::key_value(*value, base, count, map))
            .collect()
    }
    fn key_field(field: GcField, base: u32, count: u32, map: &[u32]) -> Result<FieldKey, Error> {
        Ok(FieldKey {
            mutable: field.mutable,
            storage: match field.storage {
                GcStorage::I8 => StorageKey::I8,
                GcStorage::I16 => StorageKey::I16,
                GcStorage::Value(value) => {
                    StorageKey::Value(Self::key_value(value, base, count, map)?)
                }
            },
        })
    }
    pub(crate) fn resolve_value_type(ty: ValueType, map: &[u32]) -> Result<ValueType, Error> {
        Ok(match ty {
            ValueType::Ref(ReferenceType {
                nullable,
                kind: ReferenceKind::Concrete(index),
            }) => ValueType::Ref(ReferenceType {
                nullable,
                kind: ReferenceKind::Concrete(Self::at(map, index)?),
            }),
            other => other,
        })
    }
    fn resolve_values(values: &[ValueType], map: &[u32]) -> Result<Vec<ValueType>, Error> {
        values
            .iter()
            .map(|value| Self::resolve_value_type(*value, map))
            .collect()
    }
    fn resolve_field(field: GcField, map: &[u32]) -> Result<GcField, Error> {
        Ok(GcField {
            mutable: field.mutable,
            storage: match field.storage {
                GcStorage::Value(value) => GcStorage::Value(Self::resolve_value_type(value, map)?),
                other => other,
            },
        })
    }
    pub(crate) fn intern_module(&mut self, module: &Module) -> Result<Vec<u32>, Error> {
        if module.gc_types.len() != module.signatures.len() {
            return Err(Error::Invariant("type signature alignment"));
        }
        let mut map = Vec::new();
        map.try_reserve_exact(module.gc_types.len())
            .map_err(|_| Error::Resource("type mapping"))?;
        for group in &module.rec_groups {
            if usize::try_from(group.base).map_err(|_| Error::Resource("type index"))? != map.len()
            {
                return Err(Error::Invariant("recursion group coverage"));
            }
            if group.final_flags.is_empty() {
                continue;
            }
            let count = u32::try_from(group.final_flags.len())
                .map_err(|_| Error::Resource("type count"))?;
            let mut key = Vec::new();
            for (relative, final_) in group.final_flags.iter().enumerate() {
                let local = map
                    .len()
                    .checked_add(relative)
                    .ok_or(Error::Resource("type index"))?;
                let ty = module
                    .gc_types
                    .get(local)
                    .ok_or(Error::Invariant("recursion group member"))?;
                let composite = match &ty.composite {
                    GcComposite::Function => {
                        let signature = module
                            .signatures
                            .get(local)
                            .and_then(Option::as_ref)
                            .ok_or(Error::Invariant("function type signature"))?;
                        CompositeKey::Function {
                            params: Self::key_values(&signature.params, group.base, count, &map)?,
                            results: Self::key_values(&signature.results, group.base, count, &map)?,
                        }
                    }
                    GcComposite::Struct(fields) => CompositeKey::Struct(
                        fields
                            .iter()
                            .map(|field| Self::key_field(*field, group.base, count, &map))
                            .collect::<Result<_, _>>()?,
                    ),
                    GcComposite::Array(field) => {
                        CompositeKey::Array(Self::key_field(*field, group.base, count, &map)?)
                    }
                };
                key.push(MemberKey {
                    final_: *final_,
                    supertype: ty
                        .supertype
                        .map(|index| Self::key_index(index, group.base, count, &map))
                        .transpose()?,
                    composite,
                });
            }
            if let Some(existing) = self.groups.iter().find(|group| group.key == key) {
                map.extend(existing.indices.iter().copied());
                continue;
            }
            let base =
                u32::try_from(self.types.len()).map_err(|_| Error::Resource("store types"))?;
            let end = base
                .checked_add(count)
                .ok_or(Error::Resource("store types"))?;
            map.extend(base..end);
            self.groups
                .try_reserve(1)
                .map_err(|_| Error::Resource("type groups"))?;
            self.types
                .try_reserve(group.final_flags.len())
                .map_err(|_| Error::Resource("store types"))?;
            self.signatures
                .try_reserve(group.final_flags.len())
                .map_err(|_| Error::Resource("store types"))?;
            for relative in 0..group.final_flags.len() {
                let local = usize::try_from(group.base)
                    .map_err(|_| Error::Resource("type index"))?
                    .checked_add(relative)
                    .ok_or(Error::Resource("type index"))?;
                let ty = module
                    .gc_types
                    .get(local)
                    .ok_or(Error::Invariant("recursion group member"))?;
                let composite = match &ty.composite {
                    GcComposite::Function => GcComposite::Function,
                    GcComposite::Struct(fields) => GcComposite::Struct(
                        fields
                            .iter()
                            .map(|field| Self::resolve_field(*field, &map))
                            .collect::<Result<_, _>>()?,
                    ),
                    GcComposite::Array(field) => {
                        GcComposite::Array(Self::resolve_field(*field, &map)?)
                    }
                };
                self.types.push(GcType {
                    supertype: ty
                        .supertype
                        .map(|index| Self::at(&map, index))
                        .transpose()?,
                    composite,
                });
                let signature = module
                    .signatures
                    .get(local)
                    .and_then(Option::as_ref)
                    .map(|signature| {
                        Ok::<_, Error>(Signature {
                            params: Self::resolve_values(&signature.params, &map)?,
                            results: Self::resolve_values(&signature.results, &map)?,
                        })
                    })
                    .transpose()?;
                self.signatures.push(signature);
            }
            self.groups.push(RegisteredGroup {
                key,
                indices: (base..end).collect(),
            });
        }
        if map.len() != module.gc_types.len() {
            return Err(Error::Invariant("incomplete recursion group coverage"));
        }
        Ok(map)
    }
    pub(crate) fn signature(&self, index: u32) -> Result<&Signature, Error> {
        self.signatures
            .get(usize::try_from(index).map_err(|_| Error::Resource("type index"))?)
            .and_then(Option::as_ref)
            .ok_or(Error::Invariant("store function signature"))
    }
    pub(crate) fn intern_host(
        &mut self,
        params: &[ValueType],
        results: &[ValueType],
    ) -> Result<u32, Error> {
        if params.iter().chain(results).any(|ty| {
            matches!(
                ty,
                ValueType::Ref(ReferenceType {
                    kind: ReferenceKind::Concrete(_),
                    ..
                })
            )
        }) {
            return Err(Error::Unsupported {
                feature: "module-local concrete host signature",
                offset: None,
            });
        }
        let key = vec![MemberKey {
            final_: true,
            supertype: None,
            composite: CompositeKey::Function {
                params: Self::key_values(params, 0, 0, &[])?,
                results: Self::key_values(results, 0, 0, &[])?,
            },
        }];
        if let Some(group) = self.groups.iter().find(|group| group.key == key) {
            return group
                .indices
                .first()
                .copied()
                .ok_or(Error::Invariant("empty host type group"));
        }
        let index = u32::try_from(self.types.len()).map_err(|_| Error::Resource("store types"))?;
        self.types
            .try_reserve(1)
            .map_err(|_| Error::Resource("store types"))?;
        self.signatures
            .try_reserve(1)
            .map_err(|_| Error::Resource("store types"))?;
        self.groups
            .try_reserve(1)
            .map_err(|_| Error::Resource("store types"))?;
        self.types.push(GcType {
            supertype: None,
            composite: GcComposite::Function,
        });
        self.signatures.push(Some(Signature {
            params: params.to_vec(),
            results: results.to_vec(),
        }));
        self.groups.push(RegisteredGroup {
            key,
            indices: vec![index],
        });
        Ok(index)
    }
    pub(crate) fn heap_subtype(&self, actual: ReferenceKind, target: ReferenceKind) -> bool {
        if actual == target {
            return true;
        }
        if let ReferenceKind::Concrete(index) = actual {
            let mut next = Some(index);
            let mut steps = 0usize;
            while let Some(index) = next {
                if target == ReferenceKind::Concrete(index) {
                    return true;
                }
                let Some(ty) = usize::try_from(index)
                    .ok()
                    .and_then(|index| self.types.get(index))
                else {
                    return false;
                };
                let category = match ty.composite {
                    GcComposite::Function => ReferenceKind::Function,
                    GcComposite::Struct(_) => ReferenceKind::Struct,
                    GcComposite::Array(_) => ReferenceKind::Array,
                };
                if self.heap_subtype(category, target) {
                    return true;
                }
                next = ty.supertype;
                steps += 1;
                if steps > self.types.len() {
                    return false;
                }
            }
            return false;
        }
        if let ReferenceKind::Concrete(index) = target {
            let Some(ty) = usize::try_from(index)
                .ok()
                .and_then(|index| self.types.get(index))
            else {
                return false;
            };
            return matches!(
                (actual, &ty.composite),
                (
                    ReferenceKind::None,
                    GcComposite::Struct(_) | GcComposite::Array(_)
                ) | (ReferenceKind::NoFunction, GcComposite::Function)
            );
        }
        matches!(
            (actual, target),
            (ReferenceKind::NoFunction, ReferenceKind::Function)
                | (ReferenceKind::NoExternal, ReferenceKind::External)
                | (ReferenceKind::NoException, ReferenceKind::Exception)
                | (
                    ReferenceKind::None,
                    ReferenceKind::I31
                        | ReferenceKind::Struct
                        | ReferenceKind::Array
                        | ReferenceKind::Eq
                        | ReferenceKind::Any
                )
                | (
                    ReferenceKind::I31 | ReferenceKind::Struct | ReferenceKind::Array,
                    ReferenceKind::Eq | ReferenceKind::Any
                )
                | (ReferenceKind::Eq, ReferenceKind::Any)
        )
    }
}
#[cfg(test)]
mod tests;

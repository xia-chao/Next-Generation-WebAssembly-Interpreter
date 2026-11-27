/*!
链接先验证全部外部地址与声明类型，再分配实例；共享实体别名不重复消耗存储预算。
*/
use crate::{
    memory_types::MemoryType,
    store_address::{GlobalAddress, MemoryAddress, TableAddress, TagAddress},
    store_types::{ExternAddress, FunctionEntity, GlobalEntity, ImportKind, Store, TagEntity},
    table_types::{Table, TableType},
    type_registry_types::TypeRegistry,
    types::{Module, Signature, ValueType},
    InterpreterError as Error, ReferenceValue,
};
impl<'module> Store<'module> {
    fn declared_type(&self, ty: ValueType) -> Result<(), Error> {
        if let ValueType::Ref(crate::ReferenceType {
            kind: crate::ReferenceKind::Concrete(_),
            ..
        }) = ty
        {
            return Err(Error::InvalidAddress("concrete type requires TypeId"));
        }
        Ok(())
    }

    fn value_subtype(&self, actual: ValueType, target: ValueType) -> bool {
        match (actual, target) {
            (ValueType::Ref(actual), ValueType::Ref(target)) => {
                (!actual.nullable || target.nullable)
                    && self.types.heap_subtype(actual.kind, target.kind)
            }
            _ => actual == target,
        }
    }
    fn import_type(map: &[u32], index: usize) -> Result<u32, Error> {
        map.get(index)
            .copied()
            .ok_or(Error::Invariant("import type mapping"))
    }
    fn limits_match(
        actual_minimum: u64,
        actual_maximum: Option<u64>,
        expected_minimum: u64,
        expected_maximum: Option<u64>,
    ) -> bool {
        actual_minimum >= expected_minimum
            && expected_maximum
                .is_none_or(|maximum| actual_maximum.is_some_and(|actual| actual <= maximum))
    }
    pub(crate) fn resolve_imports(
        &self,
        module: &Module,
        map: &[u32],
    ) -> Result<Vec<ExternAddress>, Error> {
        let mut imports = Vec::new();
        imports
            .try_reserve_exact(module.imports.len())
            .map_err(|_| Error::Resource("import addresses"))?;
        for import in &module.imports {
            let resolved = if let Some(instance) = self.registrations.get(&import.module) {
                self.export(*instance, &import.name).ok()
            } else {
                self.host_exports
                    .get(&import.module)
                    .and_then(|exports| exports.get(&import.name))
                    .copied()
            };
            imports.push(resolved.ok_or_else(|| Error::Link {
                module: import.module.to_owned(),
                name: import.name.to_owned(),
                reason: "unknown import",
            })?);
        }
        self.match_imports(module, map, &imports)?;
        Ok(imports)
    }
    pub(crate) fn match_imports(
        &self,
        module: &Module,
        map: &[u32],
        imports: &[ExternAddress],
    ) -> Result<(), Error> {
        if module.imports.len() != imports.len() {
            return Err(Error::Signature);
        }
        for (import, address) in module.imports.iter().zip(imports) {
            let compatible = match (&import.kind, *address) {
                (ImportKind::Function { signature }, ExternAddress::Function(address)) => {
                    self.check_store(address.store)?;
                    let actual = match self
                        .functions
                        .get(Self::index(address.index)?)
                        .ok_or(Error::InvalidAddress("function import"))?
                    {
                        FunctionEntity::Host { ty, .. } | FunctionEntity::Wasm { ty, .. } => *ty,
                    };
                    self.types.heap_subtype(
                        crate::ReferenceKind::Concrete(actual),
                        crate::ReferenceKind::Concrete(Self::import_type(map, *signature)?),
                    )
                }
                (ImportKind::Memory(expected), ExternAddress::Memory(address)) => {
                    self.check_store(address.store)?;
                    let memory = self
                        .memories
                        .get(Self::index(address.index)?)
                        .ok_or(Error::InvalidAddress("memory import"))?;
                    let actual = memory.ty;
                    actual.is64 == expected.is64
                        && Self::limits_match(
                            memory.size(),
                            actual.maximum,
                            expected.minimum,
                            expected.maximum,
                        )
                }
                (ImportKind::Table(expected), ExternAddress::Table(address)) => {
                    self.check_store(address.store)?;
                    let table = self
                        .tables
                        .get(Self::index(address.index)?)
                        .ok_or(Error::InvalidAddress("table import"))?;
                    let actual = table.ty;
                    let expected_element =
                        TypeRegistry::resolve_value_type(ValueType::Ref(expected.element), map)?;
                    actual.is64 == expected.is64
                        && Self::limits_match(
                            table.size(),
                            actual.maximum,
                            expected.minimum,
                            expected.maximum,
                        )
                        && ValueType::Ref(actual.element) == expected_element
                }
                (ImportKind::Global { ty, mutable }, ExternAddress::Global(address)) => {
                    self.check_store(address.store)?;
                    let global = self
                        .globals
                        .get(Self::index(address.index)?)
                        .ok_or(Error::InvalidAddress("global import"))?;
                    let expected = TypeRegistry::resolve_value_type(*ty, map)?;
                    global.mutable == *mutable
                        && if *mutable {
                            global.ty == expected
                        } else {
                            self.value_subtype(global.ty, expected)
                        }
                }
                (ImportKind::Tag { signature }, ExternAddress::Tag(address)) => {
                    self.check_store(address.store)?;
                    let tag = self
                        .tags
                        .get(Self::index(address.index)?)
                        .ok_or(Error::InvalidAddress("tag import"))?;
                    {
                        let expected = Self::import_type(map, *signature)?;
                        self.types.heap_subtype(
                            crate::ReferenceKind::Concrete(tag.ty),
                            crate::ReferenceKind::Concrete(expected),
                        ) && self.types.heap_subtype(
                            crate::ReferenceKind::Concrete(expected),
                            crate::ReferenceKind::Concrete(tag.ty),
                        )
                    }
                }
                _ => false,
            };
            if !compatible {
                return Err(Error::Link {
                    module: import.module.to_owned(),
                    name: import.name.to_owned(),
                    reason: "incompatible import type",
                });
            }
        }
        Ok(())
    }
    pub fn define_memory(&mut self, ty: MemoryType) -> Result<MemoryAddress, Error> {
        if self.memories.len() >= self.resources.max_memories {
            return Err(Error::Resource("memories"));
        }
        let used = self
            .memories
            .iter()
            .try_fold(0usize, |used, memory| {
                used.checked_add(memory.bytes().len())
            })
            .ok_or(Error::Resource("memory bytes"))?;
        let budget = self
            .resources
            .max_memory_bytes
            .checked_sub(used)
            .ok_or(Error::Resource("memory bytes"))?;
        let memory = crate::memory_types::LinearMemory::new(ty, budget)?;
        let address = MemoryAddress {
            store: self.id,
            index: Self::next_index(self.memories.len())?,
        };
        self.memories
            .try_reserve(1)
            .map_err(|_| Error::Resource("memories"))?;
        self.memories.push(memory);
        Ok(address)
    }
    pub fn define_table(
        &mut self,
        ty: TableType,
        initial: ReferenceValue,
    ) -> Result<TableAddress, Error> {
        self.declared_type(ValueType::Ref(ty.element))?;
        self.allocate_table(ty, initial)
    }
    pub fn define_typed_table(
        &mut self,
        mut ty: TableType,
        element: crate::TypeId,
        initial: ReferenceValue,
    ) -> Result<TableAddress, Error> {
        ty.element = self.reference_type(element, ty.element.nullable)?;
        self.allocate_table(ty, initial)
    }
    fn allocate_table(
        &mut self,
        ty: TableType,
        initial: ReferenceValue,
    ) -> Result<TableAddress, Error> {
        if self.tables.len() >= self.resources.max_tables {
            return Err(Error::Resource("tables"));
        }
        if !self.matches_value(crate::Value::Ref(initial), ValueType::Ref(ty.element)) {
            return Err(Error::Signature);
        }
        let used = self
            .tables
            .iter()
            .try_fold(0usize, |used, table| {
                used.checked_add(table.entries().len())
            })
            .ok_or(Error::Resource("table elements"))?;
        let budget = self
            .resources
            .max_table_elements
            .checked_sub(used)
            .ok_or(Error::Resource("table elements"))?;
        let table = Table::new_validated(ty, initial, budget)?;
        let address = TableAddress {
            store: self.id,
            index: Self::next_index(self.tables.len())?,
        };
        self.tables
            .try_reserve(1)
            .map_err(|_| Error::Resource("tables"))?;
        self.tables.push(table);
        Ok(address)
    }
    pub fn define_global(
        &mut self,
        ty: ValueType,
        mutable: bool,
        value: crate::Value,
    ) -> Result<GlobalAddress, Error> {
        self.declared_type(ty)?;
        self.allocate_global(ty, mutable, value)
    }
    pub fn define_typed_global(
        &mut self,
        ty: crate::TypeId,
        nullable: bool,
        mutable: bool,
        value: crate::Value,
    ) -> Result<GlobalAddress, Error> {
        let ty = ValueType::Ref(self.reference_type(ty, nullable)?);
        self.allocate_global(ty, mutable, value)
    }
    fn allocate_global(
        &mut self,
        ty: ValueType,
        mutable: bool,
        value: crate::Value,
    ) -> Result<GlobalAddress, Error> {
        if !self.matches_value(value, ty) {
            return Err(Error::Signature);
        }
        let address = GlobalAddress {
            store: self.id,
            index: Self::next_index(self.globals.len())?,
        };
        self.globals
            .try_reserve(1)
            .map_err(|_| Error::Resource("globals"))?;
        self.globals.push(GlobalEntity { ty, mutable, value });
        Ok(address)
    }
    pub fn define_tag(&mut self, params: &[ValueType]) -> Result<TagAddress, Error> {
        let ty = self.types.intern_host(params, &[])?;
        let signature = Signature {
            params: params.to_vec(),
            results: Vec::new(),
        };
        let address = TagAddress {
            store: self.id,
            index: Self::next_index(self.tags.len())?,
        };
        self.tags
            .try_reserve(1)
            .map_err(|_| Error::Resource("tags"))?;
        self.tags.push(TagEntity { ty, signature });
        Ok(address)
    }
}

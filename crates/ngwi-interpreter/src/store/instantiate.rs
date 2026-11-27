/*!
实例化先绑定共享地址，再初始化定义和主动段；失败标记保留已经发生的 Store 副作用。
*/
use crate::{
    memory_types::LinearMemory,
    store_address::{
        FuncAddress, GlobalAddress, InstanceId, MemoryAddress, TableAddress, TagAddress,
    },
    store_types::{
        Execution, ExternAddress, FunctionEntity, GlobalEntity, InstancePhase, InstanceRecord,
        Store, TagEntity,
    },
    table_types::Table,
    types::{DataMode, ElementMode, Signature},
    InterpreterError as Error, Limits, Module, Value, ValueType,
};

impl<'module> Store<'module> {
    pub fn instantiate(
        &mut self,
        module: &'module Module,
        limits: Limits,
    ) -> Result<InstanceId, Error> {
        let types = self.types.intern_module(module)?;
        let imports = self.resolve_imports(module, &types)?;
        self.allocate_instance(module, types, &imports, limits)
    }
    pub fn instantiate_with_externals(
        &mut self,
        module: &'module Module,
        imports: &[ExternAddress],
        limits: Limits,
    ) -> Result<InstanceId, Error> {
        let types = self.types.intern_module(module)?;
        self.match_imports(module, &types, imports)?;
        self.allocate_instance(module, types, imports, limits)
    }
    fn allocate_instance(
        &mut self,
        module: &'module Module,
        types: Vec<u32>,
        imports: &[ExternAddress],
        limits: Limits,
    ) -> Result<InstanceId, Error> {
        let id = InstanceId {
            store: self.id,
            index: Self::next_index(self.instances.len())?,
        };
        let mut record = InstanceRecord {
            module,
            function_export_cache: None,
            types,
            functions: Vec::new(),
            memories: Vec::new(),
            tables: Vec::new(),
            globals: Vec::new(),
            tags: Vec::new(),
            data: Vec::new(),
            elements: Vec::new(),
            phase: InstancePhase::Allocated,
        };
        record
            .functions
            .try_reserve(
                imports
                    .iter()
                    .filter(|address| matches!(address, ExternAddress::Function(_)))
                    .count()
                    .checked_add(module.functions.len())
                    .ok_or(Error::Resource("function map"))?,
            )
            .map_err(|_| Error::Resource("function map"))?;
        record
            .memories
            .try_reserve(
                imports
                    .len()
                    .checked_add(module.memories.len())
                    .ok_or(Error::Resource("memory map"))?,
            )
            .map_err(|_| Error::Resource("memory map"))?;
        record
            .tables
            .try_reserve(
                imports
                    .len()
                    .checked_add(module.tables.len())
                    .ok_or(Error::Resource("table map"))?,
            )
            .map_err(|_| Error::Resource("table map"))?;
        record
            .globals
            .try_reserve(
                imports
                    .len()
                    .checked_add(module.globals.len())
                    .ok_or(Error::Resource("global map"))?,
            )
            .map_err(|_| Error::Resource("global map"))?;
        record
            .tags
            .try_reserve(
                imports
                    .len()
                    .checked_add(module.tags.len())
                    .ok_or(Error::Resource("tag map"))?,
            )
            .map_err(|_| Error::Resource("tag map"))?;
        record
            .elements
            .try_reserve(module.elements.len())
            .map_err(|_| Error::Resource("element segments"))?;
        record
            .data
            .try_reserve(module.data.len())
            .map_err(|_| Error::Resource("data segments"))?;
        for import in imports {
            match *import {
                ExternAddress::Function(address) => record.functions.push(address),
                ExternAddress::Memory(address) => record.memories.push(address),
                ExternAddress::Table(address) => record.tables.push(address),
                ExternAddress::Global(address) => record.globals.push(address),
                ExternAddress::Tag(address) => record.tags.push(address),
            }
        }
        self.instances
            .try_reserve(1)
            .map_err(|_| Error::Resource("instances"))?;
        self.instances.push(record);
        let result = self.initialize_instance(id, limits);
        let record = self
            .instances
            .get_mut(Self::index(id.index)?)
            .ok_or(Error::InvalidAddress("instance"))?;
        record.phase = if result.is_ok() {
            InstancePhase::Ready
        } else {
            InstancePhase::Failed
        };
        result.map(|()| id)
    }
    fn initialize_instance(&mut self, id: InstanceId, limits: Limits) -> Result<(), Error> {
        let module = self
            .instances
            .get(Self::index(id.index)?)
            .ok_or(Error::InvalidAddress("instance"))?
            .module;
        for (definition, function) in module.functions.iter().enumerate() {
            let local = Self::next_index(function.signature)?;
            let ty = Execution {
                store: self,
                instance: id,
            }
            .type_index(local)?;
            let address = FuncAddress {
                store: self.id,
                index: Self::next_index(self.functions.len())?,
            };
            self.functions
                .try_reserve(1)
                .map_err(|_| Error::Resource("functions"))?;
            self.functions.push(FunctionEntity::Wasm {
                owner: id,
                definition: Self::next_index(definition)?,
                ty,
            });
            Execution {
                store: self,
                instance: id,
            }
            .record_mut()?
            .functions
            .push(address);
        }
        for definition in &module.tags {
            let ty = Execution {
                store: self,
                instance: id,
            }
            .type_index(Self::next_index(definition.signature)?)?;
            let signature = module.signature(definition.signature)?;
            let mut params = Vec::new();
            params
                .try_reserve_exact(signature.params.len())
                .map_err(|_| Error::Resource("tag signature"))?;
            for value in &signature.params {
                params.push(
                    Execution {
                        store: self,
                        instance: id,
                    }
                    .value_type(*value)?,
                );
            }
            let address = TagAddress {
                store: self.id,
                index: Self::next_index(self.tags.len())?,
            };
            self.tags
                .try_reserve(1)
                .map_err(|_| Error::Resource("tags"))?;
            self.tags.push(TagEntity {
                ty,
                signature: Signature {
                    params,
                    results: Vec::new(),
                },
            });
            Execution {
                store: self,
                instance: id,
            }
            .record_mut()?
            .tags
            .push(address);
        }
        for definition in &module.globals {
            let mut execution = Execution {
                store: self,
                instance: id,
            };
            let value = execution.evaluate_constant(&definition.initial)?;
            if !execution.matches_value(value, definition.ty) {
                return Err(Error::Invariant("global initialization type"));
            }
            let ty = execution.value_type(definition.ty)?;
            let address = GlobalAddress {
                store: execution.store.id,
                index: Self::next_index(execution.store.globals.len())?,
            };
            execution
                .store
                .globals
                .try_reserve(1)
                .map_err(|_| Error::Resource("globals"))?;
            execution.store.globals.push(GlobalEntity {
                ty,
                mutable: definition.mutable,
                value,
            });
            execution.record_mut()?.globals.push(address);
        }
        let mut table_initials = Vec::new();
        table_initials
            .try_reserve_exact(module.tables.len())
            .map_err(|_| Error::Resource("table initial values"))?;
        for definition in &module.tables {
            let mut execution = Execution {
                store: self,
                instance: id,
            };
            let Value::Ref(initial) = execution.evaluate_constant(&definition.initial)? else {
                return Err(Error::Invariant("table initialization value"));
            };
            if !execution.matches_value(Value::Ref(initial), ValueType::Ref(definition.ty.element))
            {
                return Err(Error::Invariant("table initialization type"));
            }
            table_initials.push(initial);
        }
        for segment in &module.elements {
            let mut execution = Execution {
                store: self,
                instance: id,
            };
            let mut values = Vec::new();
            values
                .try_reserve_exact(segment.values.len())
                .map_err(|_| Error::Resource("element segment"))?;
            for expression in &segment.values {
                let Value::Ref(value) = execution.evaluate_constant(expression)? else {
                    return Err(Error::Invariant("element value"));
                };
                values.push(value);
            }
            execution.record_mut()?.elements.push(Some(values));
        }
        for segment in &module.data {
            Execution {
                store: self,
                instance: id,
            }
            .record_mut()?
            .data
            .push(Some(&segment.bytes));
        }
        for ty in &module.memories {
            if self.memories.len() >= self.resources.max_memories {
                return Err(Error::Resource("memory count"));
            }
            let allocated = self
                .memories
                .iter()
                .try_fold(0_usize, |sum, memory| sum.checked_add(memory.bytes().len()))
                .ok_or(Error::Resource("memory bytes"))?;
            let remaining = self
                .resources
                .max_memory_bytes
                .checked_sub(allocated)
                .ok_or(Error::Resource("memory bytes"))?;
            let memory = LinearMemory::new(*ty, remaining)?;
            let address = MemoryAddress {
                store: self.id,
                index: Self::next_index(self.memories.len())?,
            };
            self.memories
                .try_reserve(1)
                .map_err(|_| Error::Resource("memories"))?;
            self.memories.push(memory);
            Execution {
                store: self,
                instance: id,
            }
            .record_mut()?
            .memories
            .push(address);
        }
        for (definition, initial) in module.tables.iter().zip(table_initials) {
            if self.tables.len() >= self.resources.max_tables {
                return Err(Error::Resource("table count"));
            }
            let allocated = self
                .tables
                .iter()
                .try_fold(0_usize, |sum, table| sum.checked_add(table.entries().len()))
                .ok_or(Error::Resource("table elements"))?;
            let remaining = self
                .resources
                .max_table_elements
                .checked_sub(allocated)
                .ok_or(Error::Resource("table elements"))?;
            let mut execution = Execution {
                store: self,
                instance: id,
            };
            let ValueType::Ref(element) =
                execution.value_type(ValueType::Ref(definition.ty.element))?
            else {
                return Err(Error::Invariant("table reference type"));
            };
            let mut ty = definition.ty;
            ty.element = element;
            let table = Table::new_validated(ty, initial, remaining)?;
            let address = TableAddress {
                store: execution.store.id,
                index: Self::next_index(execution.store.tables.len())?,
            };
            execution
                .store
                .tables
                .try_reserve(1)
                .map_err(|_| Error::Resource("tables"))?;
            execution.store.tables.push(table);
            execution.record_mut()?.tables.push(address);
        }
        for (segment_index, segment) in module.elements.iter().enumerate() {
            let mut execution = Execution {
                store: self,
                instance: id,
            };
            match &segment.mode {
                ElementMode::Passive => {}
                ElementMode::Declarative => {
                    *execution
                        .record_mut()?
                        .elements
                        .get_mut(segment_index)
                        .ok_or(Error::Invariant("element segment"))? = None;
                }
                ElementMode::Active { table, offset } => {
                    let offset = execution.evaluate_constant(offset)?;
                    let index = execution.table_index(*table)?;
                    let values = execution
                        .record_mut()?
                        .elements
                        .get_mut(segment_index)
                        .ok_or(Error::Invariant("element segment"))?
                        .take()
                        .ok_or(Error::Invariant("active element values"))?;
                    let ty = execution
                        .store
                        .tables
                        .get(index)
                        .ok_or(Error::InvalidAddress("table"))?
                        .ty;
                    if values.iter().any(|value| {
                        !execution
                            .store
                            .matches_value(Value::Ref(*value), ValueType::Ref(ty.element))
                    }) {
                        return Err(Error::Invariant("active element reference type"));
                    }
                    let address = Execution::value_address(offset, ty.is64)?;
                    let result = execution
                        .store
                        .tables
                        .get_mut(index)
                        .ok_or(Error::InvalidAddress("table"))?
                        .init_validated(address, 0, Self::next_index(values.len())?, &values)
                        .map_err(|_| Error::Instantiation(crate::Trap::TableOutOfBounds));
                    if let Err(error) = result {
                        *execution
                            .record_mut()?
                            .elements
                            .get_mut(segment_index)
                            .ok_or(Error::Invariant("element segment"))? = Some(values);
                        return Err(error);
                    }
                }
            }
        }
        for (segment_index, segment) in module.data.iter().enumerate() {
            let mut execution = Execution {
                store: self,
                instance: id,
            };
            match &segment.mode {
                DataMode::Passive => {}
                DataMode::Active { memory, offset } => {
                    let offset = execution.evaluate_constant(offset)?;
                    let index = execution.memory_index(*memory)?;
                    let memory = execution
                        .store
                        .memories
                        .get_mut(index)
                        .ok_or(Error::InvalidAddress("memory"))?;
                    let address = Execution::value_address(offset, memory.ty.is64)?;
                    memory
                        .init(
                            address,
                            0,
                            Self::next_index(segment.bytes.len())?,
                            &segment.bytes,
                        )
                        .map_err(Error::Instantiation)?;
                    *execution
                        .record_mut()?
                        .data
                        .get_mut(segment_index)
                        .ok_or(Error::Invariant("data segment"))? = None;
                }
            }
        }
        if let Some(start) = module.start {
            let address = Execution {
                store: self,
                instance: id,
            }
            .function_address(start)?;
            let mut fuel = limits.fuel;
            Execution {
                store: self,
                instance: id,
            }
            .call(address.index, &[], &limits, &mut fuel, 0)?;
        }
        Ok(())
    }
}

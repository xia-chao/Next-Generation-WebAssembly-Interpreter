/*!
Store 统一管理共享实体与地址身份；注册只改变后续名字解析，既有实例映射保持别名。
*/
use crate::{
    gc_types::{GcHeap, GcObject},
    store_address::*,
    store_types::{Execution, ExternAddress, FunctionEntity, InstancePhase, Store},
    types::Export,
    HostFunction, InstanceLimits, InterpreterError as Error, Limits, Module, ReferenceKind as K,
    ReferenceType, ReferenceValue as R, Value, ValueType,
};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_STORE: AtomicU64 = AtomicU64::new(1);

#[cfg(test)]
mod tests;

impl<'module> Store<'module> {
    pub fn new(resources: InstanceLimits) -> Result<Self, Error> {
        let id = NEXT_STORE
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |value| {
                value.checked_add(1)
            })
            .map_err(|_| Error::Resource("Store identity space"))?;
        Ok(Self {
            id: StoreId(id),
            instances: Vec::new(),
            functions: Vec::new(),
            memories: Vec::new(),
            tables: Vec::new(),
            globals: Vec::new(),
            tags: Vec::new(),
            heap: GcHeap::new(),
            external_wrappers: Vec::new(),
            exceptions: Vec::new(),
            types: crate::type_registry_types::TypeRegistry::default(),
            registrations: BTreeMap::new(),
            host_exports: BTreeMap::new(),
            resources,
        })
    }
    pub(crate) fn check_store(&self, id: StoreId) -> Result<(), Error> {
        if id == self.id {
            Ok(())
        } else {
            Err(Error::ForeignStore)
        }
    }
    pub(crate) fn index(index: u32) -> Result<usize, Error> {
        usize::try_from(index).map_err(|_| Error::InvalidAddress("index"))
    }
    pub(crate) fn next_index(length: usize) -> Result<u32, Error> {
        u32::try_from(length).map_err(|_| Error::Resource("runtime address space"))
    }
    pub fn module_types(&mut self, module: &Module) -> Result<Vec<TypeId>, Error> {
        let types = self.types.intern_module(module)?;
        Ok(types
            .into_iter()
            .map(|index| TypeId {
                store: self.id,
                index,
            })
            .collect())
    }
    pub fn reference_type(&self, ty: TypeId, nullable: bool) -> Result<ReferenceType, Error> {
        self.check_store(ty.store)?;
        if self.types.types.get(Self::index(ty.index)?).is_none() {
            return Err(Error::InvalidAddress("type"));
        }
        Ok(ReferenceType {
            nullable,
            kind: K::Concrete(ty.index),
        })
    }
    pub fn define_typed_host(
        &mut self,
        module: &str,
        name: &str,
        host: &'module HostFunction,
        ty: TypeId,
    ) -> Result<FuncAddress, Error> {
        self.check_store(ty.store)?;
        let signature = self.types.signature(ty.index)?;
        if host.params != signature.params || host.results != signature.results {
            return Err(Error::Signature);
        }
        let address = FuncAddress {
            store: self.id,
            index: Self::next_index(self.functions.len())?,
        };
        self.functions
            .try_reserve(1)
            .map_err(|_| Error::Resource("host functions"))?;
        self.functions
            .push(FunctionEntity::Host { host, ty: ty.index });
        self.define_external(module, name, ExternAddress::Function(address))?;
        Ok(address)
    }
    pub fn define_host(
        &mut self,
        module: &str,
        name: &str,
        host: &'module HostFunction,
    ) -> Result<FuncAddress, Error> {
        let ty = self.types.intern_host(&host.params, &host.results)?;
        let address = FuncAddress {
            store: self.id,
            index: Self::next_index(self.functions.len())?,
        };
        self.functions
            .try_reserve(1)
            .map_err(|_| Error::Resource("host functions"))?;
        self.functions.push(FunctionEntity::Host { host, ty });
        self.define_external(module, name, ExternAddress::Function(address))?;
        Ok(address)
    }
    pub fn define_external(
        &mut self,
        module: &str,
        name: &str,
        address: ExternAddress,
    ) -> Result<(), Error> {
        let valid = match address {
            ExternAddress::Function(a) => {
                self.check_store(a.store)?;
                self.functions.get(Self::index(a.index)?).is_some()
            }
            ExternAddress::Memory(a) => {
                self.check_store(a.store)?;
                self.memories.get(Self::index(a.index)?).is_some()
            }
            ExternAddress::Table(a) => {
                self.check_store(a.store)?;
                self.tables.get(Self::index(a.index)?).is_some()
            }
            ExternAddress::Global(a) => {
                self.check_store(a.store)?;
                self.globals.get(Self::index(a.index)?).is_some()
            }
            ExternAddress::Tag(a) => {
                self.check_store(a.store)?;
                self.tags.get(Self::index(a.index)?).is_some()
            }
        };
        if !valid {
            return Err(Error::InvalidAddress("external binding"));
        }
        let exports = self.host_exports.entry(module.to_owned()).or_default();
        if exports.contains_key(name) {
            return Err(Error::Host(crate::HostError::DuplicateImport));
        }
        exports.insert(name.to_owned(), address);
        Ok(())
    }
    pub fn register(&mut self, name: &str, instance: InstanceId) -> Result<(), Error> {
        self.ready_instance(instance)?;
        self.registrations.insert(name.to_owned(), instance);
        Ok(())
    }
    pub(crate) fn ready_instance(
        &self,
        instance: InstanceId,
    ) -> Result<&crate::store_types::InstanceRecord<'module>, Error> {
        self.check_store(instance.store)?;
        let record = self
            .instances
            .get(Self::index(instance.index)?)
            .ok_or(Error::InvalidAddress("instance"))?;
        if record.phase != InstancePhase::Ready {
            return Err(Error::InvalidAddress("unpublished instance"));
        }
        Ok(record)
    }
    pub fn export(&self, instance: InstanceId, name: &str) -> Result<ExternAddress, Error> {
        let record = self.ready_instance(instance)?;
        let export = record
            .module
            .exports
            .get(name)
            .ok_or_else(|| Error::MissingExport(name.to_owned()))?;
        let index = match export {
            Export::Function(i)
            | Export::Memory(i)
            | Export::Table(i)
            | Export::Global(i)
            | Export::Tag(i) => Self::index(*i)?,
        };
        Ok(match export {
            Export::Function(_) => ExternAddress::Function(
                *record
                    .functions
                    .get(index)
                    .ok_or(Error::Invariant("function export"))?,
            ),
            Export::Memory(_) => ExternAddress::Memory(
                *record
                    .memories
                    .get(index)
                    .ok_or(Error::Invariant("memory export"))?,
            ),
            Export::Table(_) => ExternAddress::Table(
                *record
                    .tables
                    .get(index)
                    .ok_or(Error::Invariant("table export"))?,
            ),
            Export::Global(_) => ExternAddress::Global(
                *record
                    .globals
                    .get(index)
                    .ok_or(Error::Invariant("global export"))?,
            ),
            Export::Tag(_) => ExternAddress::Tag(
                *record
                    .tags
                    .get(index)
                    .ok_or(Error::Invariant("tag export"))?,
            ),
        })
    }
    pub fn invoke(
        &mut self,
        instance: InstanceId,
        name: &str,
        args: &[Value],
        limits: Limits,
    ) -> Result<Vec<Value>, Error> {
        let address = self.resolve_function_export(instance, name)?;
        self.invoke_address(address, args, limits)
    }
    /*
    模块导出键与实例地址映射不可变；单项缓存借用模块键，仍在每次调用前验证实例所属与发布状态。
    */
    fn resolve_function_export(
        &mut self,
        instance: InstanceId,
        name: &str,
    ) -> Result<FuncAddress, Error> {
        let (key, address) = {
            let record = self.ready_instance(instance)?;
            if let Some((key, address)) = record.function_export_cache {
                if key == name {
                    return Ok(address);
                }
            }
            let (key, export) = record
                .module
                .exports
                .get_key_value(name)
                .ok_or_else(|| Error::MissingExport(name.to_owned()))?;
            let Export::Function(index) = export else {
                return Err(Error::Signature);
            };
            let address = *record
                .functions
                .get(Self::index(*index)?)
                .ok_or(Error::Invariant("function export"))?;
            (key.as_str(), address)
        };
        self.instances
            .get_mut(Self::index(instance.index)?)
            .ok_or(Error::InvalidAddress("instance"))?
            .function_export_cache = Some((key, address));
        Ok(address)
    }
    pub fn invoke_address(
        &mut self,
        address: FuncAddress,
        args: &[Value],
        limits: Limits,
    ) -> Result<Vec<Value>, Error> {
        self.check_store(address.store)?;
        let owner = match self
            .functions
            .get(Self::index(address.index)?)
            .ok_or(Error::InvalidAddress("function"))?
        {
            FunctionEntity::Wasm { owner, .. } => *owner,
            FunctionEntity::Host { .. } => InstanceId {
                store: self.id,
                index: 0,
            },
        };
        let mut fuel = limits.fuel;
        Execution {
            store: self,
            instance: owner,
        }
        .call(address.index, args, &limits, &mut fuel, 0)
    }
    pub fn get_global(&self, address: GlobalAddress) -> Result<Value, Error> {
        self.check_store(address.store)?;
        Ok(self
            .globals
            .get(Self::index(address.index)?)
            .ok_or(Error::InvalidAddress("global"))?
            .value)
    }
    pub fn set_global(&mut self, address: GlobalAddress, value: Value) -> Result<(), Error> {
        self.check_store(address.store)?;
        let index = Self::index(address.index)?;
        let global = self
            .globals
            .get(index)
            .ok_or(Error::InvalidAddress("global"))?;
        if !global.mutable || !self.matches_value(value, global.ty) {
            return Err(Error::Signature);
        }
        self.globals
            .get_mut(index)
            .ok_or(Error::InvalidAddress("global"))?
            .value = value;
        Ok(())
    }
    pub fn memory_bytes(&self, address: MemoryAddress) -> Result<&[u8], Error> {
        self.check_store(address.store)?;
        Ok(self
            .memories
            .get(Self::index(address.index)?)
            .ok_or(Error::InvalidAddress("memory"))?
            .bytes())
    }
    pub fn table_elements(&self, address: TableAddress) -> Result<&[R], Error> {
        self.check_store(address.store)?;
        Ok(self
            .tables
            .get(Self::index(address.index)?)
            .ok_or(Error::InvalidAddress("table"))?
            .entries())
    }
    pub fn function_reference(&self, instance: InstanceId, index: u32) -> Result<R, Error> {
        let address = self
            .ready_instance(instance)?
            .functions
            .get(Self::index(index)?)
            .copied()
            .ok_or(Error::InvalidAddress("function map"))?;
        Ok(R::Function(address))
    }
    pub(crate) fn reference_kind(&self, reference: R) -> Option<K> {
        match reference {
            R::Null(_) => None,
            R::External(_) => Some(K::External),
            R::AnyExternal(_) => Some(K::Any),
            R::I31(bits) if bits <= 0x7fff_ffff => Some(K::I31),
            R::Function(address) if address.store == self.id => {
                match self.functions.get(usize::try_from(address.index).ok()?)? {
                    FunctionEntity::Host { ty, .. } | FunctionEntity::Wasm { ty, .. } => {
                        Some(K::Concrete(*ty))
                    }
                }
            }
            R::WrappedExternal(address) if address.store == self.id => self
                .external_wrappers
                .get(usize::try_from(address.index).ok()?)
                .map(|_| K::External),
            R::Exception(address) if address.store == self.id => self
                .exceptions
                .get(usize::try_from(address.index).ok()?)
                .map(|_| K::Exception),
            R::Struct { address, ty } if address.store == self.id => match self
                .heap
                .objects
                .get(usize::try_from(address.index).ok()?)?
            {
                GcObject::Struct { .. }
                    if self.heap.object_type(address.index).ok() == Some(ty) =>
                {
                    Some(K::Concrete(ty))
                }
                _ => None,
            },
            R::Array { address, ty } if address.store == self.id => match self
                .heap
                .objects
                .get(usize::try_from(address.index).ok()?)?
            {
                GcObject::Array { .. } if self.heap.object_type(address.index).ok() == Some(ty) => {
                    Some(K::Concrete(ty))
                }
                _ => None,
            },
            _ => None,
        }
    }
    pub(crate) fn matches_value(&self, value: Value, expected: ValueType) -> bool {
        match (value, expected) {
            (Value::I32(_), ValueType::I32)
            | (Value::I64(_), ValueType::I64)
            | (Value::F32(_), ValueType::F32)
            | (Value::F64(_), ValueType::F64)
            | (Value::V128(_), ValueType::V128) => true,
            (Value::Ref(R::Null(_)), ValueType::Ref(reference)) => reference.nullable,
            (Value::Ref(reference), ValueType::Ref(expected)) => self
                .reference_kind(reference)
                .is_some_and(|kind| self.types.heap_subtype(kind, expected.kind)),
            _ => false,
        }
    }
}

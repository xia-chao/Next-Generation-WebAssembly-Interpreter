/*!
执行上下文仅借用统一 Store，模块局部索引必须先映射实体地址与规范化类型身份。
*/
use crate::{
    store_address::{FuncAddress, TagAddress},
    store_types::{Execution, InstanceRecord},
    InterpreterError as Error, Module, Value, ValueType,
};

impl<'store, 'module> Execution<'store, 'module> {
    pub(crate) fn record(&self) -> Result<&InstanceRecord<'module>, Error> {
        self.store.check_store(self.instance.store)?;
        self.store
            .instances
            .get(Self::local(self.instance.index)?)
            .ok_or(Error::InvalidAddress("instance"))
    }
    pub(crate) fn record_mut(&mut self) -> Result<&mut InstanceRecord<'module>, Error> {
        self.store.check_store(self.instance.store)?;
        self.store
            .instances
            .get_mut(Self::local(self.instance.index)?)
            .ok_or(Error::InvalidAddress("instance"))
    }
    pub(crate) fn module(&self) -> Result<&'module Module, Error> {
        Ok(self.record()?.module)
    }
    pub(crate) fn function_address(&self, index: u32) -> Result<FuncAddress, Error> {
        self.record()?
            .functions
            .get(Self::local(index)?)
            .copied()
            .ok_or(Error::Invariant("function map"))
    }
    pub(crate) fn tag_address(&self, index: u32) -> Result<TagAddress, Error> {
        self.record()?
            .tags
            .get(Self::local(index)?)
            .copied()
            .ok_or(Error::Invariant("tag map"))
    }
    pub(crate) fn memory_index(&self, index: u32) -> Result<usize, Error> {
        let address = self
            .record()?
            .memories
            .get(Self::local(index)?)
            .ok_or(Error::Invariant("memory map"))?;
        self.store.check_store(address.store)?;
        Self::local(address.index)
    }
    pub(crate) fn table_index(&self, index: u32) -> Result<usize, Error> {
        let address = self
            .record()?
            .tables
            .get(Self::local(index)?)
            .ok_or(Error::Invariant("table map"))?;
        self.store.check_store(address.store)?;
        Self::local(address.index)
    }
    pub(crate) fn global_index(&self, index: u32) -> Result<usize, Error> {
        let address = self
            .record()?
            .globals
            .get(Self::local(index)?)
            .ok_or(Error::Invariant("global map"))?;
        self.store.check_store(address.store)?;
        Self::local(address.index)
    }
    pub(crate) fn type_index(&self, index: u32) -> Result<u32, Error> {
        self.record()?
            .types
            .get(Self::local(index)?)
            .copied()
            .ok_or(Error::Invariant("type map"))
    }
    pub(crate) fn value_type(&self, ty: ValueType) -> Result<ValueType, Error> {
        crate::type_registry_types::TypeRegistry::resolve_value_type(ty, &self.record()?.types)
    }
    pub(crate) fn matches_value(&self, value: Value, expected: ValueType) -> bool {
        self.value_type(expected)
            .is_ok_and(|expected| self.store.matches_value(value, expected))
    }
}

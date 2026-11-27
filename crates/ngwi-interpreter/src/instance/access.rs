/*!
单实例便捷接口包装私有 Store，与多实例解释执行和初始化使用同一实现。
*/
use crate::{
    store_address::{InstanceId, TagAddress},
    store_types::ExternAddress,
    Instance, InterpreterError as Error, Limits, ReferenceValue, Value,
};

impl Instance<'_> {
    pub fn id(&self) -> InstanceId {
        self.id
    }
    pub fn invoke(
        &mut self,
        name: &str,
        args: &[Value],
        limits: Limits,
    ) -> Result<Vec<Value>, Error> {
        self.store.invoke(self.id, name, args, limits)
    }
    pub fn exported_global(&self, name: &str) -> Result<Value, Error> {
        let ExternAddress::Global(address) = self.store.export(self.id, name)? else {
            return Err(Error::Signature);
        };
        self.store.get_global(address)
    }
    pub fn exported_memory(&self, name: &str) -> Result<&[u8], Error> {
        let ExternAddress::Memory(address) = self.store.export(self.id, name)? else {
            return Err(Error::Signature);
        };
        self.store.memory_bytes(address)
    }
    pub fn exported_table(&self, name: &str) -> Result<&[ReferenceValue], Error> {
        let ExternAddress::Table(address) = self.store.export(self.id, name)? else {
            return Err(Error::Signature);
        };
        self.store.table_elements(address)
    }
    pub fn exported_tag(&self, name: &str) -> Result<TagAddress, Error> {
        let ExternAddress::Tag(address) = self.store.export(self.id, name)? else {
            return Err(Error::Signature);
        };
        Ok(address)
    }
}

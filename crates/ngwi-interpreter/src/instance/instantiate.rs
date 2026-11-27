/*!
便捷实例包装拥有独立 Store；显式 Store API 才在不同模块间共享实体和身份。
*/
use crate::{
    decode::loading, HostFunctions, Instance, InstanceLimits, InterpreterError as Error, Limits,
    Module, Store, Value,
};
impl Module {
    pub fn load(bytes: &[u8]) -> Result<Self, Error> {
        loading::load(bytes)
    }
    pub fn instantiate(&self, limits: Limits) -> Result<Instance<'_>, Error> {
        self.instantiate_resources(limits, InstanceLimits::default(), None)
    }
    pub fn instantiate_with_limits(
        &self,
        limits: Limits,
        resources: InstanceLimits,
    ) -> Result<Instance<'_>, Error> {
        self.instantiate_resources(limits, resources, None)
    }
    pub fn instantiate_with_imports<'module>(
        &'module self,
        limits: Limits,
        resources: InstanceLimits,
        hosts: &'module HostFunctions,
    ) -> Result<Instance<'module>, Error> {
        self.instantiate_resources(limits, resources, Some(hosts))
    }
    fn instantiate_resources<'module>(
        &'module self,
        limits: Limits,
        resources: InstanceLimits,
        hosts: Option<&'module HostFunctions>,
    ) -> Result<Instance<'module>, Error> {
        let mut store = Store::new(resources)?;
        if let Some(hosts) = hosts {
            for (module, functions) in &hosts.modules {
                for (name, function) in functions {
                    store.define_host(module, name, function)?;
                }
            }
        }
        let id = store.instantiate(self, limits)?;
        Ok(Instance { store, id })
    }
    pub fn invoke(
        &self,
        export: &str,
        args: &[Value],
        limits: Limits,
    ) -> Result<Vec<Value>, Error> {
        self.instantiate(limits)?.invoke(export, args, limits)
    }
}

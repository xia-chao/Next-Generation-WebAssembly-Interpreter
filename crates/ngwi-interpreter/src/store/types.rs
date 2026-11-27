/*!
统一 Store 拥有共享实体，实例仅保存地址映射与各自段状态；模块由调用方长期持有。
*/
use crate::{
    exception_types::ExceptionObject, gc_types::GcHeap, host_types::HostFunction,
    memory_types::LinearMemory, store_address::*, table_types::Table, types::Signature,
    InstanceLimits, Module, ReferenceValue, Value, ValueType,
};
use std::collections::BTreeMap;

#[derive(Debug)]
pub struct Store<'module> {
    pub(crate) id: StoreId,
    pub(crate) instances: Vec<InstanceRecord<'module>>,
    pub(crate) functions: Vec<FunctionEntity<'module>>,
    pub(crate) memories: Vec<LinearMemory>,
    pub(crate) tables: Vec<Table>,
    pub(crate) globals: Vec<GlobalEntity>,
    pub(crate) tags: Vec<TagEntity>,
    pub(crate) heap: GcHeap,
    pub(crate) external_wrappers: Vec<ReferenceValue>,
    pub(crate) exceptions: Vec<ExceptionObject>,
    pub(crate) types: crate::type_registry_types::TypeRegistry,
    pub(crate) registrations: BTreeMap<String, InstanceId>,
    pub(crate) host_exports: BTreeMap<String, BTreeMap<String, ExternAddress>>,
    pub(crate) resources: InstanceLimits,
}
#[derive(Debug)]
pub(crate) struct InstanceRecord<'module> {
    pub module: &'module Module,
    pub function_export_cache: Option<(&'module str, FuncAddress)>,
    pub types: Vec<u32>,
    pub functions: Vec<FuncAddress>,
    pub memories: Vec<MemoryAddress>,
    pub tables: Vec<TableAddress>,
    pub globals: Vec<GlobalAddress>,
    pub tags: Vec<TagAddress>,
    pub data: Vec<Option<&'module [u8]>>,
    pub elements: Vec<Option<Vec<ReferenceValue>>>,
    pub phase: InstancePhase,
}
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub(crate) enum InstancePhase {
    Allocated,
    Ready,
    Failed,
}
#[derive(Debug)]
pub(crate) enum FunctionEntity<'module> {
    Wasm {
        owner: InstanceId,
        definition: u32,
        ty: u32,
    },
    Host {
        host: &'module HostFunction,
        ty: u32,
    },
}
#[derive(Debug)]
pub(crate) struct GlobalEntity {
    pub ty: ValueType,
    pub mutable: bool,
    pub value: Value,
}
#[derive(Debug)]
pub(crate) struct TagEntity {
    pub ty: u32,
    pub signature: Signature,
}
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum ExternAddress {
    Function(FuncAddress),
    Memory(MemoryAddress),
    Table(TableAddress),
    Global(GlobalAddress),
    Tag(TagAddress),
}
#[derive(Debug)]
pub(crate) struct Execution<'store, 'module> {
    pub store: &'store mut Store<'module>,
    pub instance: InstanceId,
}
#[derive(Debug)]
pub(crate) struct RecGroupDefinition {
    pub base: u32,
    pub final_flags: Vec<bool>,
}
#[derive(Debug)]
pub(crate) struct ImportDefinition {
    pub module: String,
    pub name: String,
    pub kind: ImportKind,
}
#[derive(Debug, Copy, Clone)]
pub(crate) enum ImportKind {
    Function { signature: usize },
    Memory(crate::memory_types::MemoryType),
    Table(crate::table_types::TableType),
    Global { ty: ValueType, mutable: bool },
    Tag { signature: usize },
}

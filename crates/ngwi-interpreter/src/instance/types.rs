/*!
实例持有独立可变状态；模块与被动数据仅借用，不通过复制模块旁路所有权。
*/
use crate::{store_address::InstanceId, store_types::Store};

#[derive(Debug)]
pub struct Instance<'module> {
    pub(crate) store: Store<'module>,
    pub(crate) id: InstanceId,
}
#[derive(Debug, Copy, Clone)]
pub struct InstanceLimits {
    pub max_memory_bytes: usize,
    pub max_memories: usize,
    pub max_table_elements: usize,
    pub max_tables: usize,
    pub max_gc_objects: usize,
    pub max_gc_values: usize,
}

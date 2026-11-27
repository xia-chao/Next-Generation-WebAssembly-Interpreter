/*!
默认宿主内存预算独立于规范地址空间上限，调用方可显式配置。
*/
use crate::InstanceLimits;

impl Default for InstanceLimits {
    fn default() -> Self {
        Self {
            max_memory_bytes: 32 * 1024 * 1024,
            max_memories: 16,
            max_table_elements: 100_000,
            max_tables: 16,
            max_gc_objects: 100_000,
            max_gc_values: 1_000_000,
        }
    }
}

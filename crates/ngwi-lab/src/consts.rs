/*!
基线资源上限与已固定的引擎身份；更新依赖时同步核对版本标签。
*/
pub const ENGINE_VERSION: &str = "2.0.0";
pub const ENGINE_SOURCE: &str = "registry-wasmi";
pub const DEFAULT_FUEL: u64 = 10_000_000;
pub const MAX_INPUT_BYTES: u64 = 2 * 1024 * 1024;
pub const MAX_MEMORY_BYTES: usize = 32 * 1024 * 1024;
pub const MAX_TABLE_ELEMENTS: usize = 4096;

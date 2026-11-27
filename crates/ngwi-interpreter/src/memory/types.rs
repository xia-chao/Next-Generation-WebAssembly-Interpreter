/*!
线性内存的声明、存储和值访问词汇；位宽只影响地址操作数，不改变小端数据表示。
*/
#[derive(Debug, Copy, Clone)]
pub struct MemoryType {
    pub is64: bool,
    pub minimum: u64,
    pub maximum: Option<u64>,
}
#[derive(Debug)]
pub struct LinearMemory {
    pub(crate) ty: MemoryType,
    pub(crate) bytes: Vec<u8>,
    pub(crate) pages: u64,
}
#[derive(Debug, Copy, Clone)]
pub enum MemoryLoad {
    I32,
    I64,
    F32,
    F64,
    I32_8S,
    I32_8U,
    I32_16S,
    I32_16U,
    I64_8S,
    I64_8U,
    I64_16S,
    I64_16U,
    I64_32S,
    I64_32U,
}
#[derive(Debug, Copy, Clone)]
pub enum MemoryStore {
    I32,
    I64,
    F32,
    F64,
    I32_8,
    I32_16,
    I64_8,
    I64_16,
    I64_32,
}

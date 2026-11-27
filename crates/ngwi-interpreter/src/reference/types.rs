/*!
引用身份、抽象堆类别与可空约束分别记录，垃圾回收对象句柄仅标识实例管理的对象。
*/
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum ReferenceKind {
    Function,
    External,
    Any,
    Eq,
    I31,
    Struct,
    Array,
    None,
    NoFunction,
    NoExternal,
    Exception,
    NoException,
    Concrete(u32),
}
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct ReferenceType {
    pub nullable: bool,
    pub kind: ReferenceKind,
}
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum ReferenceValue {
    Null(ReferenceKind),
    Function(crate::store_address::FuncAddress),
    External(u64),
    WrappedExternal(crate::store_address::ExternRefAddress),
    AnyExternal(u64),
    I31(u32),
    Struct {
        address: crate::store_address::GcAddress,
        ty: u32,
    },
    Array {
        address: crate::store_address::GcAddress,
        ty: u32,
    },
    Exception(crate::store_address::ExceptionAddress),
}

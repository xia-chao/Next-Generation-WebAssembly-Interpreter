/*!
垃圾回收指令仅保留自有类型索引与规范操作数，解析库枚举不进入运行时。
*/
use crate::reference_types::ReferenceType;
#[derive(Debug, Copy, Clone)]
pub(crate) enum GcInstruction {
    StructNew { ty: u32, default: bool },
    StructGet { ty: u32, field: u32, signed: bool },
    StructSet { ty: u32, field: u32 },
    ArrayNew { ty: u32, default: bool },
    ArrayNewFixed { ty: u32, length: u32 },
    ArrayNewData { ty: u32, data: u32 },
    ArrayNewElem { ty: u32, element: u32 },
    ArrayGet { ty: u32, signed: bool },
    ArraySet { ty: u32 },
    ArrayLen,
    ArrayFill { ty: u32 },
    ArrayCopy { destination: u32, source: u32 },
    ArrayInitData { ty: u32, data: u32 },
    ArrayInitElem { ty: u32, element: u32 },
    RefTest(ReferenceType),
    RefCast(ReferenceType),
    RefEq,
    RefAsNonNull,
    RefI31,
    I31Get { signed: bool },
    AnyConvertExtern,
    ExternConvertAny,
}

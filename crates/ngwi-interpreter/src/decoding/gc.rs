/*!
规范垃圾回收指令显式映射为独立运行时词汇，解析器只用于输入解码。
*/
pub(crate) mod decoding {
    use crate::error::InterpreterError as Error;
    use crate::gc_instruction_types::GcInstruction as G;
    use crate::reference_types::ReferenceType;
    use crate::type_decode::decoding::heap_type;
    use wasmparser::Operator as O;
    pub(crate) fn decode(operator: &O<'_>) -> Result<Option<G>, Error> {
        Ok(Some(match *operator {
            O::StructNew {
                struct_type_index: ty,
            } => G::StructNew { ty, default: false },
            O::StructNewDefault {
                struct_type_index: ty,
            } => G::StructNew { ty, default: true },
            O::StructGet {
                struct_type_index: ty,
                field_index: field,
            }
            | O::StructGetU {
                struct_type_index: ty,
                field_index: field,
            } => G::StructGet {
                ty,
                field,
                signed: false,
            },
            O::StructGetS {
                struct_type_index: ty,
                field_index: field,
            } => G::StructGet {
                ty,
                field,
                signed: true,
            },
            O::StructSet {
                struct_type_index: ty,
                field_index: field,
            } => G::StructSet { ty, field },
            O::ArrayNew {
                array_type_index: ty,
            } => G::ArrayNew { ty, default: false },
            O::ArrayNewDefault {
                array_type_index: ty,
            } => G::ArrayNew { ty, default: true },
            O::ArrayNewFixed {
                array_type_index: ty,
                array_size: length,
            } => G::ArrayNewFixed { ty, length },
            O::ArrayNewData {
                array_type_index: ty,
                array_data_index: data,
            } => G::ArrayNewData { ty, data },
            O::ArrayNewElem {
                array_type_index: ty,
                array_elem_index: element,
            } => G::ArrayNewElem { ty, element },
            O::ArrayGet {
                array_type_index: ty,
            }
            | O::ArrayGetU {
                array_type_index: ty,
            } => G::ArrayGet { ty, signed: false },
            O::ArrayGetS {
                array_type_index: ty,
            } => G::ArrayGet { ty, signed: true },
            O::ArraySet {
                array_type_index: ty,
            } => G::ArraySet { ty },
            O::ArrayLen => G::ArrayLen,
            O::ArrayFill {
                array_type_index: ty,
            } => G::ArrayFill { ty },
            O::ArrayCopy {
                array_type_index_dst: destination,
                array_type_index_src: source,
            } => G::ArrayCopy {
                destination,
                source,
            },
            O::ArrayInitData {
                array_type_index: ty,
                array_data_index: data,
            } => G::ArrayInitData { ty, data },
            O::ArrayInitElem {
                array_type_index: ty,
                array_elem_index: element,
            } => G::ArrayInitElem { ty, element },
            O::RefTestNonNull { hty } => G::RefTest(ReferenceType {
                nullable: false,
                kind: heap_type(hty)?,
            }),
            O::RefTestNullable { hty } => G::RefTest(ReferenceType {
                nullable: true,
                kind: heap_type(hty)?,
            }),
            O::RefCastNonNull { hty } => G::RefCast(ReferenceType {
                nullable: false,
                kind: heap_type(hty)?,
            }),
            O::RefCastNullable { hty } => G::RefCast(ReferenceType {
                nullable: true,
                kind: heap_type(hty)?,
            }),
            O::RefEq => G::RefEq,
            O::RefAsNonNull => G::RefAsNonNull,
            O::RefI31 => G::RefI31,
            O::I31GetS => G::I31Get { signed: true },
            O::I31GetU => G::I31Get { signed: false },
            O::AnyConvertExtern => G::AnyConvertExtern,
            O::ExternConvertAny => G::ExternConvertAny,
            _ => return Ok(None),
        }))
    }
}

/*!
向量指令分派；所有 relaxed 操作固定选择规范确定性配置，执行结果仍需规范用例验收。
*/
pub(crate) mod execution {
    use crate::{
        floating_types::{FloatBinary, FloatUnary, NumericConversion},
        simd_error::SimdError,
        simd_float::floating,
        simd_integer::integer,
        simd_lanes::lanes,
        simd_types::{IntBinary, IntUnary, SimdImmediate, SimdInstruction, SimdOpcode},
        Value,
    };
    pub fn execute(instruction: SimdInstruction, stack: &mut Vec<Value>) -> Result<(), SimdError> {
        let immediate = instruction.immediate;
        match instruction.opcode {
            SimdOpcode::V128Const => constant(immediate, stack),
            SimdOpcode::I8x16Shuffle => shuffle(immediate, stack),
            SimdOpcode::I8x16ExtractLaneS => extract(stack, immediate, 1, true, false),
            SimdOpcode::I8x16ExtractLaneU => extract(stack, immediate, 1, false, false),
            SimdOpcode::I8x16ReplaceLane => replace(stack, immediate, 1, false),
            SimdOpcode::I16x8ExtractLaneS => extract(stack, immediate, 2, true, false),
            SimdOpcode::I16x8ExtractLaneU => extract(stack, immediate, 2, false, false),
            SimdOpcode::I16x8ReplaceLane => replace(stack, immediate, 2, false),
            SimdOpcode::I32x4ExtractLane => extract(stack, immediate, 4, false, false),
            SimdOpcode::I32x4ReplaceLane => replace(stack, immediate, 4, false),
            SimdOpcode::I64x2ExtractLane => extract(stack, immediate, 8, false, false),
            SimdOpcode::I64x2ReplaceLane => replace(stack, immediate, 8, false),
            SimdOpcode::F32x4ExtractLane => extract(stack, immediate, 4, false, true),
            SimdOpcode::F32x4ReplaceLane => replace(stack, immediate, 4, true),
            SimdOpcode::F64x2ExtractLane => extract(stack, immediate, 8, false, true),
            SimdOpcode::F64x2ReplaceLane => replace(stack, immediate, 8, true),
            SimdOpcode::I8x16Swizzle => swizzle(stack),
            SimdOpcode::I8x16Splat => splat(stack, 1, false),
            SimdOpcode::I16x8Splat => splat(stack, 2, false),
            SimdOpcode::I32x4Splat => splat(stack, 4, false),
            SimdOpcode::I64x2Splat => splat(stack, 8, false),
            SimdOpcode::F32x4Splat => splat(stack, 4, true),
            SimdOpcode::F64x2Splat => splat(stack, 8, true),
            SimdOpcode::I8x16Eq => int_binary(stack, IntBinary::Eq, 1),
            SimdOpcode::I8x16Ne => int_binary(stack, IntBinary::Ne, 1),
            SimdOpcode::I8x16LtS => int_binary(stack, IntBinary::LtS, 1),
            SimdOpcode::I8x16LtU => int_binary(stack, IntBinary::LtU, 1),
            SimdOpcode::I8x16GtS => int_binary(stack, IntBinary::GtS, 1),
            SimdOpcode::I8x16GtU => int_binary(stack, IntBinary::GtU, 1),
            SimdOpcode::I8x16LeS => int_binary(stack, IntBinary::LeS, 1),
            SimdOpcode::I8x16LeU => int_binary(stack, IntBinary::LeU, 1),
            SimdOpcode::I8x16GeS => int_binary(stack, IntBinary::GeS, 1),
            SimdOpcode::I8x16GeU => int_binary(stack, IntBinary::GeU, 1),
            SimdOpcode::I16x8Eq => int_binary(stack, IntBinary::Eq, 2),
            SimdOpcode::I16x8Ne => int_binary(stack, IntBinary::Ne, 2),
            SimdOpcode::I16x8LtS => int_binary(stack, IntBinary::LtS, 2),
            SimdOpcode::I16x8LtU => int_binary(stack, IntBinary::LtU, 2),
            SimdOpcode::I16x8GtS => int_binary(stack, IntBinary::GtS, 2),
            SimdOpcode::I16x8GtU => int_binary(stack, IntBinary::GtU, 2),
            SimdOpcode::I16x8LeS => int_binary(stack, IntBinary::LeS, 2),
            SimdOpcode::I16x8LeU => int_binary(stack, IntBinary::LeU, 2),
            SimdOpcode::I16x8GeS => int_binary(stack, IntBinary::GeS, 2),
            SimdOpcode::I16x8GeU => int_binary(stack, IntBinary::GeU, 2),
            SimdOpcode::I32x4Eq => int_binary(stack, IntBinary::Eq, 4),
            SimdOpcode::I32x4Ne => int_binary(stack, IntBinary::Ne, 4),
            SimdOpcode::I32x4LtS => int_binary(stack, IntBinary::LtS, 4),
            SimdOpcode::I32x4LtU => int_binary(stack, IntBinary::LtU, 4),
            SimdOpcode::I32x4GtS => int_binary(stack, IntBinary::GtS, 4),
            SimdOpcode::I32x4GtU => int_binary(stack, IntBinary::GtU, 4),
            SimdOpcode::I32x4LeS => int_binary(stack, IntBinary::LeS, 4),
            SimdOpcode::I32x4LeU => int_binary(stack, IntBinary::LeU, 4),
            SimdOpcode::I32x4GeS => int_binary(stack, IntBinary::GeS, 4),
            SimdOpcode::I32x4GeU => int_binary(stack, IntBinary::GeU, 4),
            SimdOpcode::I64x2Eq => int_binary(stack, IntBinary::Eq, 8),
            SimdOpcode::I64x2Ne => int_binary(stack, IntBinary::Ne, 8),
            SimdOpcode::I64x2LtS => int_binary(stack, IntBinary::LtS, 8),
            SimdOpcode::I64x2GtS => int_binary(stack, IntBinary::GtS, 8),
            SimdOpcode::I64x2LeS => int_binary(stack, IntBinary::LeS, 8),
            SimdOpcode::I64x2GeS => int_binary(stack, IntBinary::GeS, 8),
            SimdOpcode::F32x4Eq => float_binary(stack, FloatBinary::Eq, 4),
            SimdOpcode::F32x4Ne => float_binary(stack, FloatBinary::Ne, 4),
            SimdOpcode::F32x4Lt => float_binary(stack, FloatBinary::Lt, 4),
            SimdOpcode::F32x4Gt => float_binary(stack, FloatBinary::Gt, 4),
            SimdOpcode::F32x4Le => float_binary(stack, FloatBinary::Le, 4),
            SimdOpcode::F32x4Ge => float_binary(stack, FloatBinary::Ge, 4),
            SimdOpcode::F64x2Eq => float_binary(stack, FloatBinary::Eq, 8),
            SimdOpcode::F64x2Ne => float_binary(stack, FloatBinary::Ne, 8),
            SimdOpcode::F64x2Lt => float_binary(stack, FloatBinary::Lt, 8),
            SimdOpcode::F64x2Gt => float_binary(stack, FloatBinary::Gt, 8),
            SimdOpcode::F64x2Le => float_binary(stack, FloatBinary::Le, 8),
            SimdOpcode::F64x2Ge => float_binary(stack, FloatBinary::Ge, 8),
            SimdOpcode::V128Not => bitwise(stack, "not"),
            SimdOpcode::V128And => bitwise(stack, "and"),
            SimdOpcode::V128AndNot => bitwise(stack, "andnot"),
            SimdOpcode::V128Or => bitwise(stack, "or"),
            SimdOpcode::V128Xor => bitwise(stack, "xor"),
            SimdOpcode::V128Bitselect => bitwise(stack, "bitselect"),
            SimdOpcode::V128AnyTrue => bitwise(stack, "any_true"),
            SimdOpcode::I8x16Abs => int_unary(stack, IntUnary::Abs, 1),
            SimdOpcode::I8x16Neg => int_unary(stack, IntUnary::Neg, 1),
            SimdOpcode::I8x16Popcnt => int_unary(stack, IntUnary::Popcnt, 1),
            SimdOpcode::I8x16AllTrue => reduce(stack, 1, false),
            SimdOpcode::I8x16Bitmask => reduce(stack, 1, true),
            SimdOpcode::I8x16NarrowI16x8S => narrow(stack, 1, true),
            SimdOpcode::I8x16NarrowI16x8U => narrow(stack, 1, false),
            SimdOpcode::I8x16Shl => shift(stack, 1, false, false),
            SimdOpcode::I8x16ShrS => shift(stack, 1, true, true),
            SimdOpcode::I8x16ShrU => shift(stack, 1, false, true),
            SimdOpcode::I8x16Add => int_binary(stack, IntBinary::Add, 1),
            SimdOpcode::I8x16AddSatS => int_binary(stack, IntBinary::AddSatS, 1),
            SimdOpcode::I8x16AddSatU => int_binary(stack, IntBinary::AddSatU, 1),
            SimdOpcode::I8x16Sub => int_binary(stack, IntBinary::Sub, 1),
            SimdOpcode::I8x16SubSatS => int_binary(stack, IntBinary::SubSatS, 1),
            SimdOpcode::I8x16SubSatU => int_binary(stack, IntBinary::SubSatU, 1),
            SimdOpcode::I8x16MinS => int_binary(stack, IntBinary::MinS, 1),
            SimdOpcode::I8x16MinU => int_binary(stack, IntBinary::MinU, 1),
            SimdOpcode::I8x16MaxS => int_binary(stack, IntBinary::MaxS, 1),
            SimdOpcode::I8x16MaxU => int_binary(stack, IntBinary::MaxU, 1),
            SimdOpcode::I8x16AvgrU => int_binary(stack, IntBinary::AvgrU, 1),
            SimdOpcode::I16x8ExtAddPairwiseI8x16S => pairwise(stack, 2, true),
            SimdOpcode::I16x8ExtAddPairwiseI8x16U => pairwise(stack, 2, false),
            SimdOpcode::I16x8Abs => int_unary(stack, IntUnary::Abs, 2),
            SimdOpcode::I16x8Neg => int_unary(stack, IntUnary::Neg, 2),
            SimdOpcode::I16x8Q15MulrSatS => int_binary(stack, IntBinary::Q15MulrSatS, 2),
            SimdOpcode::I16x8AllTrue => reduce(stack, 2, false),
            SimdOpcode::I16x8Bitmask => reduce(stack, 2, true),
            SimdOpcode::I16x8NarrowI32x4S => narrow(stack, 2, true),
            SimdOpcode::I16x8NarrowI32x4U => narrow(stack, 2, false),
            SimdOpcode::I16x8ExtendLowI8x16S => extend(stack, 2, true, false),
            SimdOpcode::I16x8ExtendHighI8x16S => extend(stack, 2, true, true),
            SimdOpcode::I16x8ExtendLowI8x16U => extend(stack, 2, false, false),
            SimdOpcode::I16x8ExtendHighI8x16U => extend(stack, 2, false, true),
            SimdOpcode::I16x8Shl => shift(stack, 2, false, false),
            SimdOpcode::I16x8ShrS => shift(stack, 2, true, true),
            SimdOpcode::I16x8ShrU => shift(stack, 2, false, true),
            SimdOpcode::I16x8Add => int_binary(stack, IntBinary::Add, 2),
            SimdOpcode::I16x8AddSatS => int_binary(stack, IntBinary::AddSatS, 2),
            SimdOpcode::I16x8AddSatU => int_binary(stack, IntBinary::AddSatU, 2),
            SimdOpcode::I16x8Sub => int_binary(stack, IntBinary::Sub, 2),
            SimdOpcode::I16x8SubSatS => int_binary(stack, IntBinary::SubSatS, 2),
            SimdOpcode::I16x8SubSatU => int_binary(stack, IntBinary::SubSatU, 2),
            SimdOpcode::I16x8Mul => int_binary(stack, IntBinary::Mul, 2),
            SimdOpcode::I16x8MinS => int_binary(stack, IntBinary::MinS, 2),
            SimdOpcode::I16x8MinU => int_binary(stack, IntBinary::MinU, 2),
            SimdOpcode::I16x8MaxS => int_binary(stack, IntBinary::MaxS, 2),
            SimdOpcode::I16x8MaxU => int_binary(stack, IntBinary::MaxU, 2),
            SimdOpcode::I16x8AvgrU => int_binary(stack, IntBinary::AvgrU, 2),
            SimdOpcode::I16x8ExtMulLowI8x16S => extmul(stack, 2, true, false),
            SimdOpcode::I16x8ExtMulHighI8x16S => extmul(stack, 2, true, true),
            SimdOpcode::I16x8ExtMulLowI8x16U => extmul(stack, 2, false, false),
            SimdOpcode::I16x8ExtMulHighI8x16U => extmul(stack, 2, false, true),
            SimdOpcode::I32x4ExtAddPairwiseI16x8S => pairwise(stack, 4, true),
            SimdOpcode::I32x4ExtAddPairwiseI16x8U => pairwise(stack, 4, false),
            SimdOpcode::I32x4Abs => int_unary(stack, IntUnary::Abs, 4),
            SimdOpcode::I32x4Neg => int_unary(stack, IntUnary::Neg, 4),
            SimdOpcode::I32x4AllTrue => reduce(stack, 4, false),
            SimdOpcode::I32x4Bitmask => reduce(stack, 4, true),
            SimdOpcode::I32x4ExtendLowI16x8S => extend(stack, 4, true, false),
            SimdOpcode::I32x4ExtendHighI16x8S => extend(stack, 4, true, true),
            SimdOpcode::I32x4ExtendLowI16x8U => extend(stack, 4, false, false),
            SimdOpcode::I32x4ExtendHighI16x8U => extend(stack, 4, false, true),
            SimdOpcode::I32x4Shl => shift(stack, 4, false, false),
            SimdOpcode::I32x4ShrS => shift(stack, 4, true, true),
            SimdOpcode::I32x4ShrU => shift(stack, 4, false, true),
            SimdOpcode::I32x4Add => int_binary(stack, IntBinary::Add, 4),
            SimdOpcode::I32x4Sub => int_binary(stack, IntBinary::Sub, 4),
            SimdOpcode::I32x4Mul => int_binary(stack, IntBinary::Mul, 4),
            SimdOpcode::I32x4MinS => int_binary(stack, IntBinary::MinS, 4),
            SimdOpcode::I32x4MinU => int_binary(stack, IntBinary::MinU, 4),
            SimdOpcode::I32x4MaxS => int_binary(stack, IntBinary::MaxS, 4),
            SimdOpcode::I32x4MaxU => int_binary(stack, IntBinary::MaxU, 4),
            SimdOpcode::I32x4DotI16x8S => dot(stack, 2, false),
            SimdOpcode::I32x4ExtMulLowI16x8S => extmul(stack, 4, true, false),
            SimdOpcode::I32x4ExtMulHighI16x8S => extmul(stack, 4, true, true),
            SimdOpcode::I32x4ExtMulLowI16x8U => extmul(stack, 4, false, false),
            SimdOpcode::I32x4ExtMulHighI16x8U => extmul(stack, 4, false, true),
            SimdOpcode::I64x2Abs => int_unary(stack, IntUnary::Abs, 8),
            SimdOpcode::I64x2Neg => int_unary(stack, IntUnary::Neg, 8),
            SimdOpcode::I64x2AllTrue => reduce(stack, 8, false),
            SimdOpcode::I64x2Bitmask => reduce(stack, 8, true),
            SimdOpcode::I64x2ExtendLowI32x4S => extend(stack, 8, true, false),
            SimdOpcode::I64x2ExtendHighI32x4S => extend(stack, 8, true, true),
            SimdOpcode::I64x2ExtendLowI32x4U => extend(stack, 8, false, false),
            SimdOpcode::I64x2ExtendHighI32x4U => extend(stack, 8, false, true),
            SimdOpcode::I64x2Shl => shift(stack, 8, false, false),
            SimdOpcode::I64x2ShrS => shift(stack, 8, true, true),
            SimdOpcode::I64x2ShrU => shift(stack, 8, false, true),
            SimdOpcode::I64x2Add => int_binary(stack, IntBinary::Add, 8),
            SimdOpcode::I64x2Sub => int_binary(stack, IntBinary::Sub, 8),
            SimdOpcode::I64x2Mul => int_binary(stack, IntBinary::Mul, 8),
            SimdOpcode::I64x2ExtMulLowI32x4S => extmul(stack, 8, true, false),
            SimdOpcode::I64x2ExtMulHighI32x4S => extmul(stack, 8, true, true),
            SimdOpcode::I64x2ExtMulLowI32x4U => extmul(stack, 8, false, false),
            SimdOpcode::I64x2ExtMulHighI32x4U => extmul(stack, 8, false, true),
            SimdOpcode::F32x4Ceil => float_unary(stack, FloatUnary::Ceil, 4),
            SimdOpcode::F32x4Floor => float_unary(stack, FloatUnary::Floor, 4),
            SimdOpcode::F32x4Trunc => float_unary(stack, FloatUnary::Trunc, 4),
            SimdOpcode::F32x4Nearest => float_unary(stack, FloatUnary::Nearest, 4),
            SimdOpcode::F32x4Abs => float_unary(stack, FloatUnary::Abs, 4),
            SimdOpcode::F32x4Neg => float_unary(stack, FloatUnary::Neg, 4),
            SimdOpcode::F32x4Sqrt => float_unary(stack, FloatUnary::Sqrt, 4),
            SimdOpcode::F32x4Add => float_binary(stack, FloatBinary::Add, 4),
            SimdOpcode::F32x4Sub => float_binary(stack, FloatBinary::Sub, 4),
            SimdOpcode::F32x4Mul => float_binary(stack, FloatBinary::Mul, 4),
            SimdOpcode::F32x4Div => float_binary(stack, FloatBinary::Div, 4),
            SimdOpcode::F32x4Min => float_binary(stack, FloatBinary::Min, 4),
            SimdOpcode::F32x4Max => float_binary(stack, FloatBinary::Max, 4),
            SimdOpcode::F32x4PMin => pseudo(stack, 4, false),
            SimdOpcode::F32x4PMax => pseudo(stack, 4, true),
            SimdOpcode::F64x2Ceil => float_unary(stack, FloatUnary::Ceil, 8),
            SimdOpcode::F64x2Floor => float_unary(stack, FloatUnary::Floor, 8),
            SimdOpcode::F64x2Trunc => float_unary(stack, FloatUnary::Trunc, 8),
            SimdOpcode::F64x2Nearest => float_unary(stack, FloatUnary::Nearest, 8),
            SimdOpcode::F64x2Abs => float_unary(stack, FloatUnary::Abs, 8),
            SimdOpcode::F64x2Neg => float_unary(stack, FloatUnary::Neg, 8),
            SimdOpcode::F64x2Sqrt => float_unary(stack, FloatUnary::Sqrt, 8),
            SimdOpcode::F64x2Add => float_binary(stack, FloatBinary::Add, 8),
            SimdOpcode::F64x2Sub => float_binary(stack, FloatBinary::Sub, 8),
            SimdOpcode::F64x2Mul => float_binary(stack, FloatBinary::Mul, 8),
            SimdOpcode::F64x2Div => float_binary(stack, FloatBinary::Div, 8),
            SimdOpcode::F64x2Min => float_binary(stack, FloatBinary::Min, 8),
            SimdOpcode::F64x2Max => float_binary(stack, FloatBinary::Max, 8),
            SimdOpcode::F64x2PMin => pseudo(stack, 8, false),
            SimdOpcode::F64x2PMax => pseudo(stack, 8, true),
            SimdOpcode::I32x4TruncSatF32x4S => {
                convert(stack, NumericConversion::I32TruncSatF32S, 4, 4, false)
            }
            SimdOpcode::I32x4TruncSatF32x4U => {
                convert(stack, NumericConversion::I32TruncSatF32U, 4, 4, false)
            }
            SimdOpcode::F32x4ConvertI32x4S => {
                convert(stack, NumericConversion::F32ConvertI32S, 4, 4, true)
            }
            SimdOpcode::F32x4ConvertI32x4U => {
                convert(stack, NumericConversion::F32ConvertI32U, 4, 4, true)
            }
            SimdOpcode::I32x4TruncSatF64x2SZero => {
                convert(stack, NumericConversion::I32TruncSatF64S, 8, 4, false)
            }
            SimdOpcode::I32x4TruncSatF64x2UZero => {
                convert(stack, NumericConversion::I32TruncSatF64U, 8, 4, false)
            }
            SimdOpcode::F64x2ConvertLowI32x4S => {
                convert(stack, NumericConversion::F64ConvertI32S, 4, 8, true)
            }
            SimdOpcode::F64x2ConvertLowI32x4U => {
                convert(stack, NumericConversion::F64ConvertI32U, 4, 8, true)
            }
            SimdOpcode::F32x4DemoteF64x2Zero => {
                convert(stack, NumericConversion::F32DemoteF64, 8, 4, false)
            }
            SimdOpcode::F64x2PromoteLowF32x4 => {
                convert(stack, NumericConversion::F64PromoteF32, 4, 8, false)
            }
            SimdOpcode::I8x16RelaxedSwizzle => swizzle(stack),
            SimdOpcode::I32x4RelaxedTruncF32x4S => {
                convert(stack, NumericConversion::I32TruncSatF32S, 4, 4, false)
            }
            SimdOpcode::I32x4RelaxedTruncF32x4U => {
                convert(stack, NumericConversion::I32TruncSatF32U, 4, 4, false)
            }
            SimdOpcode::I32x4RelaxedTruncF64x2SZero => {
                convert(stack, NumericConversion::I32TruncSatF64S, 8, 4, false)
            }
            SimdOpcode::I32x4RelaxedTruncF64x2UZero => {
                convert(stack, NumericConversion::I32TruncSatF64U, 8, 4, false)
            }
            SimdOpcode::F32x4RelaxedMadd => ternary(stack, 4, false),
            SimdOpcode::F32x4RelaxedNmadd => ternary(stack, 4, true),
            SimdOpcode::F64x2RelaxedMadd => ternary(stack, 8, false),
            SimdOpcode::F64x2RelaxedNmadd => ternary(stack, 8, true),
            SimdOpcode::I8x16RelaxedLaneselect => bitwise(stack, "bitselect"),
            SimdOpcode::I16x8RelaxedLaneselect => bitwise(stack, "bitselect"),
            SimdOpcode::I32x4RelaxedLaneselect => bitwise(stack, "bitselect"),
            SimdOpcode::I64x2RelaxedLaneselect => bitwise(stack, "bitselect"),
            SimdOpcode::F32x4RelaxedMin => float_binary(stack, FloatBinary::Min, 4),
            SimdOpcode::F32x4RelaxedMax => float_binary(stack, FloatBinary::Max, 4),
            SimdOpcode::F64x2RelaxedMin => float_binary(stack, FloatBinary::Min, 8),
            SimdOpcode::F64x2RelaxedMax => float_binary(stack, FloatBinary::Max, 8),
            SimdOpcode::I16x8RelaxedQ15mulrS => int_binary(stack, IntBinary::Q15MulrSatS, 2),
            SimdOpcode::I16x8RelaxedDotI8x16I7x16S => dot(stack, 1, false),
            SimdOpcode::I32x4RelaxedDotI8x16I7x16AddS => dot(stack, 1, true),
        }
    }
    fn pop(stack: &mut Vec<Value>) -> Result<Value, SimdError> {
        stack.pop().ok_or(SimdError::StackUnderflow)
    }
    fn vector(stack: &mut Vec<Value>) -> Result<[u8; 16], SimdError> {
        match pop(stack)? {
            Value::V128(v) => Ok(v),
            _ => Err(SimdError::InvalidOperand),
        }
    }
    fn take2(stack: &mut Vec<Value>) -> Result<([u8; 16], [u8; 16]), SimdError> {
        let right = vector(stack)?;
        let left = vector(stack)?;
        Ok((left, right))
    }
    fn lane(immediate: SimdImmediate) -> Result<usize, SimdError> {
        match immediate {
            SimdImmediate::Lane(v) => Ok(usize::from(v)),
            _ => Err(SimdError::InvalidOperand),
        }
    }
    fn constant(immediate: SimdImmediate, stack: &mut Vec<Value>) -> Result<(), SimdError> {
        match immediate {
            SimdImmediate::Const(v) => {
                stack.push(Value::V128(v));
                Ok(())
            }
            _ => Err(SimdError::InvalidOperand),
        }
    }
    fn scalar_bits(value: Value, width: usize, float: bool) -> Result<u64, SimdError> {
        Ok(match (value, width, float) {
            (Value::I32(v), 1 | 2 | 4, false) => u64::from(u32::from_le_bytes(v.to_le_bytes())),
            (Value::I64(v), 8, false) => u64::from_le_bytes(v.to_le_bytes()),
            (Value::F32(v), 4, true) => u64::from(v.to_bits()),
            (Value::F64(v), 8, true) => v.to_bits(),
            _ => return Err(SimdError::InvalidOperand),
        })
    }
    fn splat(stack: &mut Vec<Value>, width: usize, float: bool) -> Result<(), SimdError> {
        let bits = scalar_bits(pop(stack)?, width, float)?;
        let mut result = [0; 16];
        lanes::mask(width)?;
        for index in 0..16 / width {
            lanes::write(&mut result, index, width, bits)?;
        }
        stack.push(Value::V128(result));
        Ok(())
    }
    fn extract(
        stack: &mut Vec<Value>,
        immediate: SimdImmediate,
        width: usize,
        signed: bool,
        float: bool,
    ) -> Result<(), SimdError> {
        let value = vector(stack)?;
        let index = lane(immediate)?;
        let bits = lanes::read(&value, index, width)?;
        let out = if float {
            floating::read(&value, index, width)?
        } else if width == 8 {
            Value::I64(i64::from_le_bytes(bits.to_le_bytes()))
        } else {
            let bits = if signed {
                lanes::bits(lanes::signed(bits, width)?)
            } else {
                bits
            };
            let bytes = bits.to_le_bytes();
            Value::I32(i32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
        };
        stack.push(out);
        Ok(())
    }
    fn replace(
        stack: &mut Vec<Value>,
        immediate: SimdImmediate,
        width: usize,
        float: bool,
    ) -> Result<(), SimdError> {
        let bits = scalar_bits(pop(stack)?, width, float)?;
        let mut value = vector(stack)?;
        lanes::write(&mut value, lane(immediate)?, width, bits)?;
        stack.push(Value::V128(value));
        Ok(())
    }
    fn shuffle(immediate: SimdImmediate, stack: &mut Vec<Value>) -> Result<(), SimdError> {
        let SimdImmediate::Shuffle(indices) = immediate else {
            return Err(SimdError::InvalidOperand);
        };
        let (left, right) = take2(stack)?;
        let mut result = [0; 16];
        for (output, index) in result.iter_mut().zip(indices) {
            *output = if index < 16 {
                left[usize::from(index)]
            } else if index < 32 {
                right[usize::from(index - 16)]
            } else {
                return Err(SimdError::InvalidLane);
            };
        }
        stack.push(Value::V128(result));
        Ok(())
    }
    fn swizzle(stack: &mut Vec<Value>) -> Result<(), SimdError> {
        let (value, indices) = take2(stack)?;
        let mut result = [0; 16];
        for (output, index) in result.iter_mut().zip(indices) {
            *output = if index < 16 {
                value[usize::from(index)]
            } else {
                0
            };
        }
        stack.push(Value::V128(result));
        Ok(())
    }
    fn bitwise(stack: &mut Vec<Value>, op: &str) -> Result<(), SimdError> {
        let mut result = [0; 16];
        if op == "any_true" {
            let v = vector(stack)?;
            stack.push(Value::I32(i32::from(v.iter().any(|v| *v != 0))));
            return Ok(());
        }
        if op == "not" {
            let value = vector(stack)?;
            for (out, v) in result.iter_mut().zip(value) {
                *out = !v;
            }
        } else if op == "bitselect" {
            let mask = vector(stack)?;
            let (left, right) = take2(stack)?;
            for index in 0..16 {
                result[index] = (left[index] & mask[index]) | (right[index] & !mask[index]);
            }
        } else {
            let (left, right) = take2(stack)?;
            for index in 0..16 {
                result[index] = match op {
                    "and" => left[index] & right[index],
                    "andnot" => left[index] & !right[index],
                    "or" => left[index] | right[index],
                    "xor" => left[index] ^ right[index],
                    _ => return Err(SimdError::InvalidOperand),
                };
            }
        }
        stack.push(Value::V128(result));
        Ok(())
    }
    fn int_unary(stack: &mut Vec<Value>, op: IntUnary, width: usize) -> Result<(), SimdError> {
        let value = vector(stack)?;
        stack.push(Value::V128(integer::unary(op, value, width)?));
        Ok(())
    }
    fn int_binary(stack: &mut Vec<Value>, op: IntBinary, width: usize) -> Result<(), SimdError> {
        let (left, right) = take2(stack)?;
        stack.push(Value::V128(integer::binary(op, left, right, width)?));
        Ok(())
    }
    fn shift(
        stack: &mut Vec<Value>,
        width: usize,
        signed: bool,
        right: bool,
    ) -> Result<(), SimdError> {
        let Value::I32(amount) = pop(stack)? else {
            return Err(SimdError::InvalidOperand);
        };
        let v = vector(stack)?;
        stack.push(Value::V128(integer::shift(
            v,
            u32::from_le_bytes(amount.to_le_bytes()),
            width,
            signed,
            right,
        )?));
        Ok(())
    }
    fn reduce(stack: &mut Vec<Value>, width: usize, bitmask: bool) -> Result<(), SimdError> {
        let value = vector(stack)?;
        stack.push(Value::I32(integer::reduction(value, width, bitmask)?));
        Ok(())
    }
    fn narrow(stack: &mut Vec<Value>, width: usize, signed: bool) -> Result<(), SimdError> {
        let (left, right) = take2(stack)?;
        stack.push(Value::V128(integer::narrow(left, right, width, signed)?));
        Ok(())
    }
    fn extend(
        stack: &mut Vec<Value>,
        width: usize,
        signed: bool,
        high: bool,
    ) -> Result<(), SimdError> {
        let v = vector(stack)?;
        stack.push(Value::V128(integer::extend(v, width, signed, high)?));
        Ok(())
    }
    fn extmul(
        stack: &mut Vec<Value>,
        width: usize,
        signed: bool,
        high: bool,
    ) -> Result<(), SimdError> {
        let (left, right) = take2(stack)?;
        stack.push(Value::V128(integer::extmul(
            left, right, width, signed, high,
        )?));
        Ok(())
    }
    fn pairwise(stack: &mut Vec<Value>, width: usize, signed: bool) -> Result<(), SimdError> {
        let v = vector(stack)?;
        stack.push(Value::V128(integer::pairwise(v, width, signed)?));
        Ok(())
    }
    fn dot(stack: &mut Vec<Value>, source: usize, add: bool) -> Result<(), SimdError> {
        let add = if add { Some(vector(stack)?) } else { None };
        let (left, right) = take2(stack)?;
        stack.push(Value::V128(integer::dot(left, right, source, add)?));
        Ok(())
    }
    fn float_unary(stack: &mut Vec<Value>, op: FloatUnary, width: usize) -> Result<(), SimdError> {
        let v = vector(stack)?;
        stack.push(Value::V128(floating::unary(op, v, width)?));
        Ok(())
    }
    fn float_binary(
        stack: &mut Vec<Value>,
        op: FloatBinary,
        width: usize,
    ) -> Result<(), SimdError> {
        let (left, right) = take2(stack)?;
        stack.push(Value::V128(floating::binary(op, left, right, width)?));
        Ok(())
    }
    fn pseudo(stack: &mut Vec<Value>, width: usize, maximum: bool) -> Result<(), SimdError> {
        let (left, right) = take2(stack)?;
        stack.push(Value::V128(floating::pseudo(left, right, width, maximum)?));
        Ok(())
    }
    fn ternary(stack: &mut Vec<Value>, width: usize, negative: bool) -> Result<(), SimdError> {
        let add = vector(stack)?;
        let (left, right) = take2(stack)?;
        stack.push(Value::V128(floating::ternary(
            left, right, add, width, negative,
        )?));
        Ok(())
    }
    fn convert(
        stack: &mut Vec<Value>,
        op: NumericConversion,
        source: usize,
        target: usize,
        integer: bool,
    ) -> Result<(), SimdError> {
        let v = vector(stack)?;
        stack.push(Value::V128(floating::convert(
            op, v, source, target, integer,
        )?));
        Ok(())
    }
}
#[cfg(test)]
mod tests;

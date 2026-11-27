/*!
标量浮点语义；整数转换通过 IEEE 比特分解，禁止宿主饱和强转掩盖规范 trap。
*/
pub(crate) mod operations {
    use crate::{
        floating_error::FloatingError,
        floating_types::{FloatBinary, FloatUnary, NumericConversion},
        Trap, Value,
    };
    fn invariant() -> FloatingError {
        FloatingError::InvalidOperand
    }
    fn trap(kind: Trap) -> FloatingError {
        FloatingError::Trap(kind)
    }
    pub fn unary(op: FloatUnary, value: Value) -> Result<Value, FloatingError> {
        Ok(match value {
            Value::F32(a) => Value::F32(match op {
                FloatUnary::Abs => a.abs(),
                FloatUnary::Neg => -a,
                FloatUnary::Ceil => a.ceil(),
                FloatUnary::Floor => a.floor(),
                FloatUnary::Trunc => a.trunc(),
                FloatUnary::Nearest => a.round_ties_even(),
                FloatUnary::Sqrt => a.sqrt(),
            }),
            Value::F64(a) => Value::F64(match op {
                FloatUnary::Abs => a.abs(),
                FloatUnary::Neg => -a,
                FloatUnary::Ceil => a.ceil(),
                FloatUnary::Floor => a.floor(),
                FloatUnary::Trunc => a.trunc(),
                FloatUnary::Nearest => a.round_ties_even(),
                FloatUnary::Sqrt => a.sqrt(),
            }),
            _ => return Err(invariant()),
        })
    }
    pub fn binary(op: FloatBinary, lhs: Value, rhs: Value) -> Result<Value, FloatingError> {
        match (lhs, rhs) {
            (Value::F32(a), Value::F32(b)) => Ok(match op {
                FloatBinary::Add => Value::F32(a + b),
                FloatBinary::Sub => Value::F32(a - b),
                FloatBinary::Mul => Value::F32(a * b),
                FloatBinary::Div => Value::F32(a / b),
                FloatBinary::CopySign => Value::F32(a.copysign(b)),
                FloatBinary::Min => Value::F32(if a.is_nan() || b.is_nan() {
                    f32::NAN
                } else if a == b {
                    f32::from_bits(a.to_bits() | b.to_bits())
                } else if a < b {
                    a
                } else {
                    b
                }),
                FloatBinary::Max => Value::F32(if a.is_nan() || b.is_nan() {
                    f32::NAN
                } else if a == b {
                    f32::from_bits(a.to_bits() & b.to_bits())
                } else if a > b {
                    a
                } else {
                    b
                }),
                FloatBinary::Eq => Value::I32(i32::from(a == b)),
                FloatBinary::Ne => Value::I32(i32::from(a != b)),
                FloatBinary::Lt => Value::I32(i32::from(a < b)),
                FloatBinary::Gt => Value::I32(i32::from(a > b)),
                FloatBinary::Le => Value::I32(i32::from(a <= b)),
                FloatBinary::Ge => Value::I32(i32::from(a >= b)),
            }),
            (Value::F64(a), Value::F64(b)) => Ok(match op {
                FloatBinary::Add => Value::F64(a + b),
                FloatBinary::Sub => Value::F64(a - b),
                FloatBinary::Mul => Value::F64(a * b),
                FloatBinary::Div => Value::F64(a / b),
                FloatBinary::CopySign => Value::F64(a.copysign(b)),
                FloatBinary::Min => Value::F64(if a.is_nan() || b.is_nan() {
                    f64::NAN
                } else if a == b {
                    f64::from_bits(a.to_bits() | b.to_bits())
                } else if a < b {
                    a
                } else {
                    b
                }),
                FloatBinary::Max => Value::F64(if a.is_nan() || b.is_nan() {
                    f64::NAN
                } else if a == b {
                    f64::from_bits(a.to_bits() & b.to_bits())
                } else if a > b {
                    a
                } else {
                    b
                }),
                FloatBinary::Eq => Value::I32(i32::from(a == b)),
                FloatBinary::Ne => Value::I32(i32::from(a != b)),
                FloatBinary::Lt => Value::I32(i32::from(a < b)),
                FloatBinary::Gt => Value::I32(i32::from(a > b)),
                FloatBinary::Le => Value::I32(i32::from(a <= b)),
                FloatBinary::Ge => Value::I32(i32::from(a >= b)),
            }),
            _ => Err(invariant()),
        }
    }
    pub fn convert(op: NumericConversion, value: Value) -> Result<Value, FloatingError> {
        match (op, value) {
            (NumericConversion::I32TruncF32S, Value::F32(v)) => {
                truncate(f64::from(v), 32, true, false)
            }
            (NumericConversion::I32TruncF32U, Value::F32(v)) => {
                truncate(f64::from(v), 32, false, false)
            }
            (NumericConversion::I32TruncF64S, Value::F64(v)) => truncate(v, 32, true, false),
            (NumericConversion::I32TruncF64U, Value::F64(v)) => truncate(v, 32, false, false),
            (NumericConversion::I64TruncF32S, Value::F32(v)) => {
                truncate(f64::from(v), 64, true, false)
            }
            (NumericConversion::I64TruncF32U, Value::F32(v)) => {
                truncate(f64::from(v), 64, false, false)
            }
            (NumericConversion::I64TruncF64S, Value::F64(v)) => truncate(v, 64, true, false),
            (NumericConversion::I64TruncF64U, Value::F64(v)) => truncate(v, 64, false, false),
            (NumericConversion::I32TruncSatF32S, Value::F32(v)) => {
                truncate(f64::from(v), 32, true, true)
            }
            (NumericConversion::I32TruncSatF32U, Value::F32(v)) => {
                truncate(f64::from(v), 32, false, true)
            }
            (NumericConversion::I32TruncSatF64S, Value::F64(v)) => truncate(v, 32, true, true),
            (NumericConversion::I32TruncSatF64U, Value::F64(v)) => truncate(v, 32, false, true),
            (NumericConversion::I64TruncSatF32S, Value::F32(v)) => {
                truncate(f64::from(v), 64, true, true)
            }
            (NumericConversion::I64TruncSatF32U, Value::F32(v)) => {
                truncate(f64::from(v), 64, false, true)
            }
            (NumericConversion::I64TruncSatF64S, Value::F64(v)) => truncate(v, 64, true, true),
            (NumericConversion::I64TruncSatF64U, Value::F64(v)) => truncate(v, 64, false, true),
            (NumericConversion::F32ConvertI32S, Value::I32(v)) => Ok(Value::F32(f32::from_bits(
                u32::try_from(integer_bits(u64::from(v.unsigned_abs()), v < 0, 23, 127))
                    .map_err(|_| invariant())?,
            ))),
            (NumericConversion::F32ConvertI32U, Value::I32(v)) => Ok(Value::F32(f32::from_bits(
                u32::try_from(integer_bits(
                    u64::from(u32::from_ne_bytes(v.to_ne_bytes())),
                    false,
                    23,
                    127,
                ))
                .map_err(|_| invariant())?,
            ))),
            (NumericConversion::F32ConvertI64S, Value::I64(v)) => Ok(Value::F32(f32::from_bits(
                u32::try_from(integer_bits(v.unsigned_abs(), v < 0, 23, 127))
                    .map_err(|_| invariant())?,
            ))),
            (NumericConversion::F32ConvertI64U, Value::I64(v)) => Ok(Value::F32(f32::from_bits(
                u32::try_from(integer_bits(
                    u64::from_ne_bytes(v.to_ne_bytes()),
                    false,
                    23,
                    127,
                ))
                .map_err(|_| invariant())?,
            ))),
            (NumericConversion::F64ConvertI32S, Value::I32(v)) => Ok(Value::F64(f64::from_bits(
                integer_bits(u64::from(v.unsigned_abs()), v < 0, 52, 1023),
            ))),
            (NumericConversion::F64ConvertI32U, Value::I32(v)) => {
                Ok(Value::F64(f64::from_bits(integer_bits(
                    u64::from(u32::from_ne_bytes(v.to_ne_bytes())),
                    false,
                    52,
                    1023,
                ))))
            }
            (NumericConversion::F64ConvertI64S, Value::I64(v)) => Ok(Value::F64(f64::from_bits(
                integer_bits(v.unsigned_abs(), v < 0, 52, 1023),
            ))),
            (NumericConversion::F64ConvertI64U, Value::I64(v)) => Ok(Value::F64(f64::from_bits(
                integer_bits(u64::from_ne_bytes(v.to_ne_bytes()), false, 52, 1023),
            ))),
            (NumericConversion::F32DemoteF64, Value::F64(v)) => Ok(Value::F32(demote(v)?)),
            (NumericConversion::F64PromoteF32, Value::F32(v)) => Ok(Value::F64(f64::from(v))),
            (NumericConversion::I32ReinterpretF32, Value::F32(v)) => {
                Ok(Value::I32(i32::from_ne_bytes(v.to_bits().to_ne_bytes())))
            }
            (NumericConversion::I64ReinterpretF64, Value::F64(v)) => {
                Ok(Value::I64(i64::from_ne_bytes(v.to_bits().to_ne_bytes())))
            }
            (NumericConversion::F32ReinterpretI32, Value::I32(v)) => Ok(Value::F32(
                f32::from_bits(u32::from_ne_bytes(v.to_ne_bytes())),
            )),
            (NumericConversion::F64ReinterpretI64, Value::I64(v)) => Ok(Value::F64(
                f64::from_bits(u64::from_ne_bytes(v.to_ne_bytes())),
            )),
            _ => Err(invariant()),
        }
    }
    /*
    输入先截去小数，再检查目标整数区间；负小数截成零可用于无符号转换。
    */
    fn truncate(
        value: f64,
        width: u32,
        signed: bool,
        saturating: bool,
    ) -> Result<Value, FloatingError> {
        if value.is_nan() {
            return if saturating {
                integer_value(0, width)
            } else {
                Err(trap(Trap::InvalidConversionToInteger))
            };
        }
        let negative = value.is_sign_negative();
        let maximum = if signed {
            (1_u128 << (width - 1)) - 1
        } else {
            (1_u128 << width) - 1
        };
        let minimum_magnitude = if signed { 1_u128 << (width - 1) } else { 0 };
        let bits = value.to_bits();
        let exponent = i32::try_from((bits >> 52) & 0x7ff).map_err(|_| invariant())? - 1023;
        let significand = u128::from((bits & ((1_u64 << 52) - 1)) | (1_u64 << 52));
        let magnitude = if exponent < 0 {
            Some(0)
        } else if exponent > 127 {
            None
        } else if exponent >= 52 {
            Some(significand << u32::try_from(exponent - 52).map_err(|_| invariant())?)
        } else {
            Some(significand >> u32::try_from(52 - exponent).map_err(|_| invariant())?)
        };
        let limit = if negative { minimum_magnitude } else { maximum };
        let magnitude = match magnitude {
            Some(magnitude) if magnitude <= limit => magnitude,
            _ if saturating => limit,
            _ => return Err(trap(Trap::IntegerOverflow)),
        };
        let magnitude = u64::try_from(magnitude).map_err(|_| invariant())?;
        integer_value(
            if negative {
                magnitude.wrapping_neg()
            } else {
                magnitude
            },
            width,
        )
    }
    fn integer_value(bits: u64, width: u32) -> Result<Value, FloatingError> {
        if width == 64 {
            return Ok(Value::I64(i64::from_ne_bytes(bits.to_ne_bytes())));
        }
        let bytes = bits.to_le_bytes();
        Ok(Value::I32(i32::from_le_bytes([
            bytes[0], bytes[1], bytes[2], bytes[3],
        ])))
    }
    /*
    所有整数源先以绝对值表示，直接向目标精度舍入一次，避免经过 f64 的二次舍入。
    */
    fn integer_bits(magnitude: u64, negative: bool, fraction: u32, bias: u64) -> u64 {
        let sign = u64::from(negative) << (fraction + if fraction == 23 { 8 } else { 11 });
        if magnitude == 0 {
            return sign;
        }
        let exponent = 63 - magnitude.leading_zeros();
        let mut encoded_exponent = u64::from(exponent) + bias;
        let mut significand = if exponent > fraction {
            rounded_shift(magnitude, exponent - fraction)
        } else {
            magnitude << (fraction - exponent)
        };
        if significand == 1_u64 << (fraction + 1) {
            significand >>= 1;
            encoded_exponent += 1;
        }
        sign | (encoded_exponent << fraction) | (significand & ((1_u64 << fraction) - 1))
    }
    fn rounded_shift(value: u64, shift: u32) -> u64 {
        if shift == 0 {
            return value;
        }
        if shift > 64 {
            return 0;
        }
        if shift == 64 {
            return u64::from(value > (1_u64 << 63));
        }
        let truncated = value >> shift;
        let remainder = value & ((1_u64 << shift) - 1);
        let halfway = 1_u64 << (shift - 1);
        truncated + u64::from(remainder > halfway || (remainder == halfway && truncated & 1 != 0))
    }
    /*
    降精度同时处理目标次正规数；NaN 使用规范允许的规范 NaN。
    */
    fn demote(value: f64) -> Result<f32, FloatingError> {
        let bits = value.to_bits();
        let sign = u32::try_from(bits >> 63).map_err(|_| invariant())? << 31;
        let exponent_bits = (bits >> 52) & 0x7ff;
        let fraction = bits & ((1_u64 << 52) - 1);
        if exponent_bits == 0x7ff {
            return Ok(f32::from_bits(
                sign | if fraction == 0 {
                    0x7f80_0000
                } else {
                    0x7fc0_0000
                },
            ));
        }
        if exponent_bits == 0 {
            return Ok(f32::from_bits(sign));
        }
        let exponent = i32::try_from(exponent_bits).map_err(|_| invariant())? - 1023;
        if exponent > 127 {
            return Ok(f32::from_bits(sign | 0x7f80_0000));
        }
        let significand = fraction | (1_u64 << 52);
        let shift = if exponent < -126 {
            u32::try_from(-exponent - 97).map_err(|_| invariant())?
        } else {
            29
        };
        let rounded = rounded_shift(significand, shift);
        let encoded = if exponent < -126 {
            rounded
        } else {
            (u64::try_from(exponent + 127).map_err(|_| invariant())? << 23) + rounded
                - (1_u64 << 23)
        };
        Ok(f32::from_bits(
            sign | u32::try_from(encoded).map_err(|_| invariant())?,
        ))
    }
}
#[cfg(test)]
mod tests;

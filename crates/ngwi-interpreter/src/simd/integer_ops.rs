/*!
整数向量逐 lane 执行；扩展和点积先在宽表示中计算，再显式保留目标低位。
*/
pub(crate) mod integer {
    use crate::{
        simd_error::SimdError,
        simd_lanes::lanes,
        simd_types::{IntBinary, IntUnary},
    };
    pub fn unary(op: IntUnary, value: [u8; 16], width: usize) -> Result<[u8; 16], SimdError> {
        let mut result = [0; 16];
        let mask = lanes::mask(width)?;
        for index in 0..16 / width {
            let bits = lanes::read(&value, index, width)?;
            let signed = lanes::signed(bits, width)?;
            let output = match op {
                IntUnary::Abs => signed.unsigned_abs(),
                IntUnary::Neg => lanes::bits(signed.wrapping_neg()),
                IntUnary::Popcnt => u64::from((bits & mask).count_ones()),
            };
            lanes::write(&mut result, index, width, output)?;
        }
        Ok(result)
    }
    pub fn binary(
        op: IntBinary,
        left: [u8; 16],
        right: [u8; 16],
        width: usize,
    ) -> Result<[u8; 16], SimdError> {
        let mut result = [0; 16];
        let mask = lanes::mask(width)?;
        let high = i128::from(mask >> 1);
        let low = -high - 1;
        for index in 0..16 / width {
            let a = lanes::read(&left, index, width)?;
            let b = lanes::read(&right, index, width)?;
            let sa = lanes::signed(a, width)?;
            let sb = lanes::signed(b, width)?;
            let truth = |value: bool| if value { mask } else { 0 };
            let signed_bits = |value: i128| -> Result<u64, SimdError> {
                Ok(lanes::bits(
                    i64::try_from(value.clamp(low, high)).map_err(|_| SimdError::InvalidOperand)?,
                ))
            };
            let out = match op {
                IntBinary::Add => a.wrapping_add(b),
                IntBinary::Sub => a.wrapping_sub(b),
                IntBinary::Mul => a.wrapping_mul(b),
                IntBinary::AddSatS => signed_bits(i128::from(sa) + i128::from(sb))?,
                IntBinary::SubSatS => signed_bits(i128::from(sa) - i128::from(sb))?,
                IntBinary::AddSatU => {
                    u64::try_from((u128::from(a) + u128::from(b)).min(u128::from(mask)))
                        .map_err(|_| SimdError::InvalidOperand)?
                }
                IntBinary::SubSatU => a.saturating_sub(b),
                IntBinary::MinS => lanes::bits(sa.min(sb)),
                IntBinary::MaxS => lanes::bits(sa.max(sb)),
                IntBinary::MinU => a.min(b),
                IntBinary::MaxU => a.max(b),
                IntBinary::AvgrU => (a + b + 1) >> 1,
                IntBinary::Q15MulrSatS => {
                    signed_bits((i128::from(sa) * i128::from(sb) + 0x4000) >> 15)?
                }
                IntBinary::Eq => truth(a == b),
                IntBinary::Ne => truth(a != b),
                IntBinary::LtS => truth(sa < sb),
                IntBinary::LtU => truth(a < b),
                IntBinary::GtS => truth(sa > sb),
                IntBinary::GtU => truth(a > b),
                IntBinary::LeS => truth(sa <= sb),
                IntBinary::LeU => truth(a <= b),
                IntBinary::GeS => truth(sa >= sb),
                IntBinary::GeU => truth(a >= b),
            };
            lanes::write(&mut result, index, width, out)?;
        }
        Ok(result)
    }
    pub fn shift(
        value: [u8; 16],
        amount: u32,
        width: usize,
        signed: bool,
        right: bool,
    ) -> Result<[u8; 16], SimdError> {
        let mut result = [0; 16];
        lanes::mask(width)?;
        let amount = amount % u32::try_from(width * 8).map_err(|_| SimdError::InvalidOperand)?;
        for index in 0..16 / width {
            let input = lanes::read(&value, index, width)?;
            let output = if !right {
                input << amount
            } else if signed {
                lanes::bits(lanes::signed(input, width)? >> amount)
            } else {
                input >> amount
            };
            lanes::write(&mut result, index, width, output)?;
        }
        Ok(result)
    }
    pub fn reduction(value: [u8; 16], width: usize, bitmask: bool) -> Result<i32, SimdError> {
        let mut bits = 0;
        lanes::mask(width)?;
        for index in 0..16 / width {
            let lane = lanes::read(&value, index, width)?;
            if bitmask {
                bits |= i32::from(lanes::signed(lane, width)? < 0) << index;
            } else if lane == 0 {
                return Ok(0);
            }
        }
        Ok(if bitmask { bits } else { 1 })
    }
    pub fn narrow(
        left: [u8; 16],
        right: [u8; 16],
        target: usize,
        signed: bool,
    ) -> Result<[u8; 16], SimdError> {
        let mut result = [0; 16];
        let source = target * 2;
        let mask = lanes::mask(target)?;
        let high = if signed {
            i64::try_from(mask >> 1).map_err(|_| SimdError::InvalidOperand)?
        } else {
            i64::try_from(mask).map_err(|_| SimdError::InvalidOperand)?
        };
        let low = if signed { -high - 1 } else { 0 };
        for (half, vector) in [left, right].iter().enumerate() {
            for index in 0..16 / source {
                let value =
                    lanes::signed(lanes::read(vector, index, source)?, source)?.clamp(low, high);
                lanes::write(
                    &mut result,
                    half * (16 / source) + index,
                    target,
                    lanes::bits(value),
                )?;
            }
        }
        Ok(result)
    }
    pub fn extend(
        value: [u8; 16],
        target: usize,
        signed: bool,
        high: bool,
    ) -> Result<[u8; 16], SimdError> {
        let mut result = [0; 16];
        let source = target / 2;
        lanes::mask(source)?;
        lanes::mask(target)?;
        let offset = if high { 16 / target } else { 0 };
        for index in 0..16 / target {
            let bits = lanes::read(&value, index + offset, source)?;
            let bits = if signed {
                lanes::bits(lanes::signed(bits, source)?)
            } else {
                bits
            };
            lanes::write(&mut result, index, target, bits)?;
        }
        Ok(result)
    }
    pub fn extmul(
        left: [u8; 16],
        right: [u8; 16],
        target: usize,
        signed: bool,
        high: bool,
    ) -> Result<[u8; 16], SimdError> {
        let left = extend(left, target, signed, high)?;
        let right = extend(right, target, signed, high)?;
        binary(IntBinary::Mul, left, right, target)
    }
    pub fn pairwise(value: [u8; 16], target: usize, signed: bool) -> Result<[u8; 16], SimdError> {
        let mut result = [0; 16];
        let source = target / 2;
        lanes::mask(source)?;
        lanes::mask(target)?;
        for index in 0..16 / target {
            let a = lanes::read(&value, index * 2, source)?;
            let b = lanes::read(&value, index * 2 + 1, source)?;
            let out = if signed {
                lanes::bits(lanes::signed(a, source)?.wrapping_add(lanes::signed(b, source)?))
            } else {
                a + b
            };
            lanes::write(&mut result, index, target, out)?;
        }
        Ok(result)
    }
    pub fn dot(
        left: [u8; 16],
        right: [u8; 16],
        source: usize,
        add: Option<[u8; 16]>,
    ) -> Result<[u8; 16], SimdError> {
        let mut result = [0; 16];
        let target = if add.is_some() { 4 } else { source * 2 };
        lanes::mask(source)?;
        lanes::mask(target)?;
        let count = target / source;
        for index in 0..16 / target {
            let mut sum = if let Some(add) = add {
                i128::from(lanes::signed(lanes::read(&add, index, target)?, target)?)
            } else {
                0
            };
            for part in 0..count {
                let a = lanes::signed(lanes::read(&left, index * count + part, source)?, source)?;
                let b = lanes::signed(lanes::read(&right, index * count + part, source)?, source)?;
                sum += i128::from(a) * i128::from(b);
            }
            let bits = sum.to_le_bytes();
            let mut low = [0; 8];
            low.copy_from_slice(&bits[..8]);
            lanes::write(&mut result, index, target, u64::from_le_bytes(low))?;
        }
        Ok(result)
    }
}

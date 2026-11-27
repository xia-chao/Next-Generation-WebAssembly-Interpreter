/*!
独立 i32 运算语义；位重解释显式保留比特，除法失败与回绕算术分别处理。
*/
pub(crate) mod integer {
    use crate::{types::IntegerBinary, Trap};
    pub fn evaluate(op: IntegerBinary, lhs: i32, rhs: i32) -> Result<i32, Trap> {
        let a = u32::from_ne_bytes(lhs.to_ne_bytes());
        let b = u32::from_ne_bytes(rhs.to_ne_bytes());
        let bits = |value: u32| i32::from_ne_bytes(value.to_ne_bytes());
        Ok(match op {
            IntegerBinary::Add => lhs.wrapping_add(rhs),
            IntegerBinary::Sub => lhs.wrapping_sub(rhs),
            IntegerBinary::Mul => lhs.wrapping_mul(rhs),
            IntegerBinary::DivS => {
                if rhs == 0 {
                    return Err(Trap::IntegerDivisionByZero);
                }
                lhs.checked_div(rhs).ok_or(Trap::IntegerOverflow)?
            }
            IntegerBinary::DivU => bits(a.checked_div(b).ok_or(Trap::IntegerDivisionByZero)?),
            IntegerBinary::RemS => {
                if rhs == 0 {
                    return Err(Trap::IntegerDivisionByZero);
                }
                lhs.wrapping_rem(rhs)
            }
            IntegerBinary::RemU => bits(a.checked_rem(b).ok_or(Trap::IntegerDivisionByZero)?),
            IntegerBinary::And => lhs & rhs,
            IntegerBinary::Or => lhs | rhs,
            IntegerBinary::Xor => lhs ^ rhs,
            IntegerBinary::Shl => lhs.wrapping_shl(b),
            IntegerBinary::ShrS => lhs.wrapping_shr(b),
            IntegerBinary::ShrU => bits(a.wrapping_shr(b)),
            IntegerBinary::Rotl => lhs.rotate_left(b),
            IntegerBinary::Rotr => lhs.rotate_right(b),
            IntegerBinary::Eq => i32::from(lhs == rhs),
            IntegerBinary::Ne => i32::from(lhs != rhs),
            IntegerBinary::LtS => i32::from(lhs < rhs),
            IntegerBinary::LtU => i32::from(a < b),
            IntegerBinary::GtS => i32::from(lhs > rhs),
            IntegerBinary::GtU => i32::from(a > b),
            IntegerBinary::LeS => i32::from(lhs <= rhs),
            IntegerBinary::LeU => i32::from(a <= b),
            IntegerBinary::GeS => i32::from(lhs >= rhs),
            IntegerBinary::GeU => i32::from(a >= b),
        })
    }
}

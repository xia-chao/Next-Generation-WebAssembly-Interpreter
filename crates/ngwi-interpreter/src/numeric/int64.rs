/*!
独立实现六十四位整数运算；比较产生 i32，移位只消费低六位，除法保留具名陷阱。
*/
pub(crate) mod integer64 {
    use crate::{types::IntegerBinary, Trap, Value};

    pub fn evaluate(op: IntegerBinary, lhs: i64, rhs: i64) -> Result<Value, Trap> {
        let a = u64::from_ne_bytes(lhs.to_ne_bytes());
        let b = u64::from_ne_bytes(rhs.to_ne_bytes());
        let bits = |value: u64| i64::from_ne_bytes(value.to_ne_bytes());
        let shift = u32::from(b.to_le_bytes()[0] & 63);
        let value = match op {
            IntegerBinary::Eq => return Ok(Value::I32(i32::from(lhs == rhs))),
            IntegerBinary::Ne => return Ok(Value::I32(i32::from(lhs != rhs))),
            IntegerBinary::LtS => return Ok(Value::I32(i32::from(lhs < rhs))),
            IntegerBinary::LtU => return Ok(Value::I32(i32::from(a < b))),
            IntegerBinary::GtS => return Ok(Value::I32(i32::from(lhs > rhs))),
            IntegerBinary::GtU => return Ok(Value::I32(i32::from(a > b))),
            IntegerBinary::LeS => return Ok(Value::I32(i32::from(lhs <= rhs))),
            IntegerBinary::LeU => return Ok(Value::I32(i32::from(a <= b))),
            IntegerBinary::GeS => return Ok(Value::I32(i32::from(lhs >= rhs))),
            IntegerBinary::GeU => return Ok(Value::I32(i32::from(a >= b))),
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
            IntegerBinary::Shl => lhs.wrapping_shl(shift),
            IntegerBinary::ShrS => lhs.wrapping_shr(shift),
            IntegerBinary::ShrU => bits(a.wrapping_shr(shift)),
            IntegerBinary::Rotl => lhs.rotate_left(shift),
            IntegerBinary::Rotr => lhs.rotate_right(shift),
        };
        Ok(Value::I64(value))
    }
}

#[cfg(test)]
mod tests;

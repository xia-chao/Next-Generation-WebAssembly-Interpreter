/*!
翻译期选择纯算术入口；执行时不再按通用算术枚举二次选择，不改变失败语义。
*/
pub(crate) mod kernels {
    use super::super::types::BinaryHandler;
    use crate::{types::IntegerBinary, Trap};
    pub fn select(operation: IntegerBinary) -> BinaryHandler {
        match operation {
            IntegerBinary::Add => kernel_add,
            IntegerBinary::Sub => kernel_sub,
            IntegerBinary::Mul => kernel_mul,
            IntegerBinary::And => kernel_and,
            IntegerBinary::Or => kernel_or,
            IntegerBinary::Xor => kernel_xor,
            IntegerBinary::Shl => kernel_shl,
            IntegerBinary::ShrS => kernel_shrs,
            IntegerBinary::ShrU => kernel_shru,
            IntegerBinary::Rotl => kernel_rotl,
            IntegerBinary::Rotr => kernel_rotr,
            IntegerBinary::Eq => kernel_eq,
            IntegerBinary::Ne => kernel_ne,
            IntegerBinary::LtS => kernel_lts,
            IntegerBinary::LtU => kernel_ltu,
            IntegerBinary::GtS => kernel_gts,
            IntegerBinary::GtU => kernel_gtu,
            IntegerBinary::LeS => kernel_les,
            IntegerBinary::LeU => kernel_leu,
            IntegerBinary::GeS => kernel_ges,
            IntegerBinary::GeU => kernel_geu,
            IntegerBinary::DivS => kernel_divs,
            IntegerBinary::RemS => kernel_rems,
            IntegerBinary::DivU => kernel_divu,
            IntegerBinary::RemU => kernel_remu,
        }
    }
    fn kernel_add(lhs: i32, rhs: i32) -> Result<i32, Trap> {
        Ok(lhs.wrapping_add(rhs))
    }
    fn kernel_sub(lhs: i32, rhs: i32) -> Result<i32, Trap> {
        Ok(lhs.wrapping_sub(rhs))
    }
    fn kernel_mul(lhs: i32, rhs: i32) -> Result<i32, Trap> {
        Ok(lhs.wrapping_mul(rhs))
    }
    fn kernel_and(lhs: i32, rhs: i32) -> Result<i32, Trap> {
        Ok(lhs & rhs)
    }
    fn kernel_or(lhs: i32, rhs: i32) -> Result<i32, Trap> {
        Ok(lhs | rhs)
    }
    fn kernel_xor(lhs: i32, rhs: i32) -> Result<i32, Trap> {
        Ok(lhs ^ rhs)
    }
    fn kernel_shl(lhs: i32, rhs: i32) -> Result<i32, Trap> {
        Ok(lhs.wrapping_shl(u32::from_ne_bytes(rhs.to_ne_bytes())))
    }
    fn kernel_shrs(lhs: i32, rhs: i32) -> Result<i32, Trap> {
        Ok(lhs.wrapping_shr(u32::from_ne_bytes(rhs.to_ne_bytes())))
    }
    fn kernel_shru(lhs: i32, rhs: i32) -> Result<i32, Trap> {
        Ok(i32::from_ne_bytes(
            u32::from_ne_bytes(lhs.to_ne_bytes())
                .wrapping_shr(u32::from_ne_bytes(rhs.to_ne_bytes()))
                .to_ne_bytes(),
        ))
    }
    fn kernel_rotl(lhs: i32, rhs: i32) -> Result<i32, Trap> {
        Ok(lhs.rotate_left(u32::from_ne_bytes(rhs.to_ne_bytes())))
    }
    fn kernel_rotr(lhs: i32, rhs: i32) -> Result<i32, Trap> {
        Ok(lhs.rotate_right(u32::from_ne_bytes(rhs.to_ne_bytes())))
    }
    fn kernel_eq(lhs: i32, rhs: i32) -> Result<i32, Trap> {
        Ok(i32::from(lhs == rhs))
    }
    fn kernel_ne(lhs: i32, rhs: i32) -> Result<i32, Trap> {
        Ok(i32::from(lhs != rhs))
    }
    fn kernel_lts(lhs: i32, rhs: i32) -> Result<i32, Trap> {
        Ok(i32::from(lhs < rhs))
    }
    fn kernel_ltu(lhs: i32, rhs: i32) -> Result<i32, Trap> {
        Ok(i32::from(
            u32::from_ne_bytes(lhs.to_ne_bytes()) < u32::from_ne_bytes(rhs.to_ne_bytes()),
        ))
    }
    fn kernel_gts(lhs: i32, rhs: i32) -> Result<i32, Trap> {
        Ok(i32::from(lhs > rhs))
    }
    fn kernel_gtu(lhs: i32, rhs: i32) -> Result<i32, Trap> {
        Ok(i32::from(
            u32::from_ne_bytes(lhs.to_ne_bytes()) > u32::from_ne_bytes(rhs.to_ne_bytes()),
        ))
    }
    fn kernel_les(lhs: i32, rhs: i32) -> Result<i32, Trap> {
        Ok(i32::from(lhs <= rhs))
    }
    fn kernel_leu(lhs: i32, rhs: i32) -> Result<i32, Trap> {
        Ok(i32::from(
            u32::from_ne_bytes(lhs.to_ne_bytes()) <= u32::from_ne_bytes(rhs.to_ne_bytes()),
        ))
    }
    fn kernel_ges(lhs: i32, rhs: i32) -> Result<i32, Trap> {
        Ok(i32::from(lhs >= rhs))
    }
    fn kernel_geu(lhs: i32, rhs: i32) -> Result<i32, Trap> {
        Ok(i32::from(
            u32::from_ne_bytes(lhs.to_ne_bytes()) >= u32::from_ne_bytes(rhs.to_ne_bytes()),
        ))
    }
    fn kernel_divs(lhs: i32, rhs: i32) -> Result<i32, Trap> {
        if rhs == 0 {
            return Err(Trap::IntegerDivisionByZero);
        }
        lhs.checked_div(rhs).ok_or(Trap::IntegerOverflow)
    }
    fn kernel_rems(lhs: i32, rhs: i32) -> Result<i32, Trap> {
        if rhs == 0 {
            return Err(Trap::IntegerDivisionByZero);
        }
        Ok(lhs.wrapping_rem(rhs))
    }
    fn kernel_divu(lhs: i32, rhs: i32) -> Result<i32, Trap> {
        let value = u32::from_ne_bytes(lhs.to_ne_bytes())
            .checked_div(u32::from_ne_bytes(rhs.to_ne_bytes()))
            .ok_or(Trap::IntegerDivisionByZero)?;
        Ok(i32::from_ne_bytes(value.to_ne_bytes()))
    }
    fn kernel_remu(lhs: i32, rhs: i32) -> Result<i32, Trap> {
        let value = u32::from_ne_bytes(lhs.to_ne_bytes())
            .checked_rem(u32::from_ne_bytes(rhs.to_ne_bytes()))
            .ok_or(Trap::IntegerDivisionByZero)?;
        Ok(i32::from_ne_bytes(value.to_ne_bytes()))
    }
}

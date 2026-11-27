/*!
A64 指令编码只组合已检查的字段；分支位移以当前指令为起点的四字节字数计量。
寄存器编号 31 的含义由具体指令决定，内存基址解释为 SP，其余数据寄存器解释为零寄存器。
*/
#![forbid(unsafe_code)]
pub(crate) mod encoder {
    use crate::NativeError;

    fn register(value: u8) -> Result<u32, NativeError> {
        if value > 31 {
            return Err(NativeError::Encoding("register out of range"));
        }
        Ok(u32::from(value))
    }
    fn registers(rd: u8, rn: u8, rm: u8) -> Result<u32, NativeError> {
        Ok(register(rd)? | (register(rn)? << 5) | (register(rm)? << 16))
    }
    fn size(wide: bool) -> u32 {
        u32::from(wide) << 31
    }
    fn move_wide(rd: u8, imm: u16, shift: u8, wide: bool, base: u32) -> Result<u32, NativeError> {
        let maximum = if wide { 48 } else { 16 };
        if shift > maximum || !shift.is_multiple_of(16) {
            return Err(NativeError::Encoding("move-wide shift out of range"));
        }
        Ok(base
            | size(wide)
            | (u32::from(shift / 16) << 21)
            | (u32::from(imm) << 5)
            | register(rd)?)
    }
    pub fn movz(rd: u8, imm: u16, shift: u8, wide: bool) -> Result<u32, NativeError> {
        move_wide(rd, imm, shift, wide, 0x5280_0000)
    }
    pub fn movk(rd: u8, imm: u16, shift: u8, wide: bool) -> Result<u32, NativeError> {
        move_wide(rd, imm, shift, wide, 0x7280_0000)
    }
    fn memory(
        rt: u8,
        rn: u8,
        byte_offset: usize,
        wide: bool,
        base: u32,
    ) -> Result<u32, NativeError> {
        let width = if wide { 8 } else { 4 };
        if !byte_offset.is_multiple_of(width) || byte_offset / width > 4095 {
            return Err(NativeError::Encoding(
                "load-store offset out of range or unaligned",
            ));
        }
        let offset = u32::try_from(byte_offset / width)
            .map_err(|_| NativeError::Encoding("load-store offset conversion"))?;
        Ok(base | (u32::from(wide) << 30) | (offset << 10) | (register(rn)? << 5) | register(rt)?)
    }
    pub fn load(rt: u8, rn: u8, byte_offset: usize, wide: bool) -> Result<u32, NativeError> {
        memory(rt, rn, byte_offset, wide, 0xb940_0000)
    }
    pub fn store(rt: u8, rn: u8, byte_offset: usize, wide: bool) -> Result<u32, NativeError> {
        memory(rt, rn, byte_offset, wide, 0xb900_0000)
    }
    pub fn add(rd: u8, rn: u8, rm: u8, wide: bool) -> Result<u32, NativeError> {
        Ok(0x0b00_0000 | size(wide) | registers(rd, rn, rm)?)
    }
    pub fn sub(rd: u8, rn: u8, rm: u8, wide: bool) -> Result<u32, NativeError> {
        Ok(0x4b00_0000 | size(wide) | registers(rd, rn, rm)?)
    }
    pub fn mul32(rd: u8, rn: u8, rm: u8) -> Result<u32, NativeError> {
        Ok(0x1b00_7c00 | registers(rd, rn, rm)?)
    }
    pub fn logic32(rd: u8, rn: u8, rm: u8, kind: u8) -> Result<u32, NativeError> {
        let base = match kind {
            0 => 0x0a00_0000,
            1 => 0x2a00_0000,
            2 => 0x4a00_0000,
            _ => return Err(NativeError::Encoding("logical operation out of range")),
        };
        Ok(base | registers(rd, rn, rm)?)
    }
    pub fn shift32(rd: u8, rn: u8, rm: u8, right: bool, signed: bool) -> Result<u32, NativeError> {
        let base = match (right, signed) {
            (false, _) => 0x1ac0_2000,
            (true, false) => 0x1ac0_2400,
            (true, true) => 0x1ac0_2800,
        };
        Ok(base | registers(rd, rn, rm)?)
    }
    pub fn divide32(rd: u8, rn: u8, rm: u8, signed: bool) -> Result<u32, NativeError> {
        Ok((if signed { 0x1ac0_0c00 } else { 0x1ac0_0800 }) | registers(rd, rn, rm)?)
    }
    pub fn msub32(rd: u8, rn: u8, rm: u8, ra: u8) -> Result<u32, NativeError> {
        Ok(0x1b00_8000 | registers(rd, rn, rm)? | (register(ra)? << 10))
    }
    pub fn compare(rn: u8, rm: u8, wide: bool) -> Result<u32, NativeError> {
        Ok(0x6b00_0000 | size(wide) | registers(31, rn, rm)?)
    }
    pub fn cset32(rd: u8, condition: u8) -> Result<u32, NativeError> {
        /*
        CSET 是 CSINC 零寄存器别名，机器字段使用反条件；AL 与 NV 不属于此别名允许范围。
        */
        if condition >= 14 {
            return Err(NativeError::Encoding(
                "conditional-set condition out of range",
            ));
        }
        Ok(0x1a9f_07e0 | (u32::from(condition ^ 1) << 12) | register(rd)?)
    }
    fn displacement(delta_words: i32, bits: u32) -> Result<u32, NativeError> {
        let limit = 1_i32 << (bits - 1);
        if delta_words < -limit || delta_words >= limit {
            return Err(NativeError::Encoding("branch displacement out of range"));
        }
        Ok(u32::from_le_bytes(delta_words.to_le_bytes()) & ((1_u32 << bits) - 1))
    }
    pub fn cbz(rt: u8, delta_words: i32, wide: bool) -> Result<u32, NativeError> {
        Ok(0x3400_0000 | size(wide) | (displacement(delta_words, 19)? << 5) | register(rt)?)
    }
    pub fn branch(delta_words: i32) -> Result<u32, NativeError> {
        Ok(0x1400_0000 | displacement(delta_words, 26)?)
    }
    pub fn branch_cond(condition: u8, delta_words: i32) -> Result<u32, NativeError> {
        if condition > 15 {
            return Err(NativeError::Encoding("branch condition out of range"));
        }
        Ok(0x5400_0000 | (displacement(delta_words, 19)? << 5) | u32::from(condition))
    }
    pub fn negate32(rd: u8, rn: u8) -> Result<u32, NativeError> {
        sub(rd, 31, rn, false)
    }
    pub fn rotate_right32(rd: u8, rn: u8, rm: u8) -> Result<u32, NativeError> {
        Ok(0x1ac0_2c00 | registers(rd, rn, rm)?)
    }
    pub fn clz32(rd: u8, rn: u8) -> Result<u32, NativeError> {
        Ok(0x5ac0_1000 | (register(rn)? << 5) | register(rd)?)
    }
    pub fn rbit32(rd: u8, rn: u8) -> Result<u32, NativeError> {
        Ok(0x5ac0_0000 | (register(rn)? << 5) | register(rd)?)
    }
    pub fn ret() -> u32 {
        0xd65f_03c0
    }
}

/*!
向量 lane 的小端字节访问；范围检查保护执行器的内部不变量。
*/
pub(crate) mod lanes {
    use crate::simd_error::SimdError;
    pub fn mask(width: usize) -> Result<u64, SimdError> {
        Ok(match width {
            1 => 0xff,
            2 => 0xffff,
            4 => 0xffff_ffff,
            8 => u64::MAX,
            _ => return Err(SimdError::InvalidLane),
        })
    }
    pub fn read(vector: &[u8; 16], index: usize, width: usize) -> Result<u64, SimdError> {
        mask(width)?;
        let start = index.checked_mul(width).ok_or(SimdError::InvalidLane)?;
        let end = start.checked_add(width).ok_or(SimdError::InvalidLane)?;
        let source = vector.get(start..end).ok_or(SimdError::InvalidLane)?;
        let mut bytes = [0_u8; 8];
        bytes[..width].copy_from_slice(source);
        Ok(u64::from_le_bytes(bytes))
    }
    pub fn write(
        vector: &mut [u8; 16],
        index: usize,
        width: usize,
        value: u64,
    ) -> Result<(), SimdError> {
        mask(width)?;
        let start = index.checked_mul(width).ok_or(SimdError::InvalidLane)?;
        let end = start.checked_add(width).ok_or(SimdError::InvalidLane)?;
        let target = vector.get_mut(start..end).ok_or(SimdError::InvalidLane)?;
        target.copy_from_slice(&value.to_le_bytes()[..width]);
        Ok(())
    }
    pub fn signed(value: u64, width: usize) -> Result<i64, SimdError> {
        let mask = mask(width)?;
        let sign = (mask >> 1) + 1;
        Ok(i64::from_le_bytes(
            (if value & sign == 0 {
                value & mask
            } else {
                value | !mask
            })
            .to_le_bytes(),
        ))
    }
    pub fn bits(value: i64) -> u64 {
        u64::from_le_bytes(value.to_le_bytes())
    }
}

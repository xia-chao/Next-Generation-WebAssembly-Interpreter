/*!
向量内存指令的字节变换；调用方先检查整个访问区间，再调用本模块，不能拆成部分写入。
*/
pub(crate) mod memory {
    use crate::{simd_error::SimdError, simd_lanes::lanes, simd_types::SimdMemoryOp};
    pub fn access_bytes(op: SimdMemoryOp) -> Result<usize, SimdError> {
        Ok(match op {
            SimdMemoryOp::Load | SimdMemoryOp::Store => 16,
            SimdMemoryOp::Extend { source_width, .. } => {
                if ![1, 2, 4].contains(&source_width) {
                    return Err(SimdError::InvalidOperand);
                }
                8
            }
            SimdMemoryOp::Splat { width }
            | SimdMemoryOp::Zero { width }
            | SimdMemoryOp::LoadLane { width, .. }
            | SimdMemoryOp::StoreLane { width, .. } => {
                lanes::mask(width)?;
                width
            }
        })
    }
    pub fn load(
        op: SimdMemoryOp,
        source: &[u8],
        previous: Option<[u8; 16]>,
    ) -> Result<[u8; 16], SimdError> {
        if source.len() != access_bytes(op)? {
            return Err(SimdError::InvalidOperand);
        }
        let mut result = [0; 16];
        match op {
            SimdMemoryOp::Load => result.copy_from_slice(source),
            SimdMemoryOp::Extend {
                source_width,
                signed,
            } => {
                let target = source_width * 2;
                for (index, source) in source.chunks_exact(source_width).enumerate() {
                    let mut bytes = [0; 8];
                    bytes[..source_width].copy_from_slice(source);
                    let bits = u64::from_le_bytes(bytes);
                    let bits = if signed {
                        lanes::bits(lanes::signed(bits, source_width)?)
                    } else {
                        bits
                    };
                    lanes::write(&mut result, index, target, bits)?;
                }
            }
            SimdMemoryOp::Splat { width } => {
                for lane in result.chunks_exact_mut(width) {
                    lane.copy_from_slice(source);
                }
            }
            SimdMemoryOp::Zero { width } => result[..width].copy_from_slice(source),
            SimdMemoryOp::LoadLane { width, lane } => {
                result = previous.ok_or(SimdError::InvalidOperand)?;
                let mut bytes = [0; 8];
                bytes[..width].copy_from_slice(source);
                lanes::write(
                    &mut result,
                    usize::from(lane),
                    width,
                    u64::from_le_bytes(bytes),
                )?;
            }
            SimdMemoryOp::Store | SimdMemoryOp::StoreLane { .. } => {
                return Err(SimdError::InvalidOperand)
            }
        }
        Ok(result)
    }
    pub fn store(op: SimdMemoryOp, value: [u8; 16]) -> Result<Vec<u8>, SimdError> {
        match op {
            SimdMemoryOp::Store => Ok(value.to_vec()),
            SimdMemoryOp::StoreLane { width, lane } => {
                lanes::read(&value, usize::from(lane), width)?;
                let start = usize::from(lane) * width;
                Ok(value[start..start + width].to_vec())
            }
            _ => Err(SimdError::InvalidOperand),
        }
    }
}

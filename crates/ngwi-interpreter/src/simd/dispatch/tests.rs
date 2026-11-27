/*!
向量边界验证覆盖 lane 字节序、饱和、溢出、掩码、内存整段访问和精度转换。
*/
mod cases {
    use crate::{
        simd_error::SimdError,
        simd_integer::integer,
        simd_lanes::lanes,
        simd_memory::memory,
        simd_types::{IntBinary, SimdMemoryOp},
    };
    #[test]
    fn little_endian_lanes_and_indices_are_explicit() -> Result<(), Box<dyn std::error::Error>> {
        let mut vector = [0; 16];
        lanes::write(&mut vector, 1, 4, 0x1234_abcd)?;
        assert_eq!(&vector[4..8], &[0xcd, 0xab, 0x34, 0x12]);
        assert_eq!(lanes::read(&vector, 1, 4)?, 0x1234_abcd);
        assert_eq!(lanes::read(&vector, 4, 4), Err(SimdError::InvalidLane));
        assert_eq!(lanes::signed(0xff, 1)?, -1);
        assert_eq!(lanes::signed(0x8000, 2)?, -32768);
        Ok(())
    }
    #[test]
    fn signed_narrow_unsigned_saturation_uses_signed_input(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let mut input = [0; 16];
        for (index, value) in [0xffff, 0, 255, 256, 32767, 32768, 2, 3].iter().enumerate() {
            lanes::write(&mut input, index, 2, *value)?;
        }
        let out = integer::narrow(input, input, 1, false)?;
        assert_eq!(
            out,
            [0, 0, 255, 255, 255, 0, 2, 3, 0, 0, 255, 255, 255, 0, 2, 3]
        );
        Ok(())
    }
    #[test]
    fn q15_saturation_and_dot_wrap_at_destination_width() -> Result<(), Box<dyn std::error::Error>>
    {
        let mut input = [0; 16];
        for index in 0..8 {
            lanes::write(&mut input, index, 2, 32768)?;
        }
        let out = integer::binary(IntBinary::Q15MulrSatS, input, input, 2)?;
        assert_eq!(lanes::read(&out, 0, 2)?, 32767);
        let dot = integer::dot(input, input, 2, None)?;
        assert_eq!(lanes::read(&dot, 0, 4)?, 0x8000_0000);
        Ok(())
    }
    #[test]
    fn vector_loads_preserve_unaffected_lanes_and_sign_extend(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let previous = [0xaa; 16];
        let loaded = memory::load(
            SimdMemoryOp::LoadLane { width: 2, lane: 3 },
            &[0x12, 0x34],
            Some(previous),
        )?;
        assert_eq!(&loaded[6..8], &[0x12, 0x34]);
        assert_eq!(loaded[0], 0xaa);
        assert_eq!(loaded[8], 0xaa);
        let extended = memory::load(
            SimdMemoryOp::Extend {
                source_width: 1,
                signed: true,
            },
            &[0x80, 0xff, 0, 1, 2, 3, 4, 5],
            None,
        )?;
        assert_eq!(lanes::read(&extended, 0, 2)?, 0xff80);
        assert_eq!(lanes::read(&extended, 1, 2)?, 0xffff);
        assert_eq!(
            memory::load(SimdMemoryOp::Load, &[0; 15], None),
            Err(SimdError::InvalidOperand)
        );
        assert_eq!(
            memory::store(SimdMemoryOp::StoreLane { width: 2, lane: 3 }, loaded)?,
            [0x12, 0x34]
        );
        Ok(())
    }
}

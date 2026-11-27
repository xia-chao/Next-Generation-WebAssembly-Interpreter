/*!
锁定独立手写汇编经 Apple clang 实际生成的指令字，顺序与归档 oracle.s 完全相同。
*/
#![forbid(unsafe_code)]
mod cases {
    use crate::{encoding::encoder, NativeError};

    #[test]
    fn aarch64_encoding_matches_assembled_oracle() -> Result<(), NativeError> {
        let actual = [
            encoder::movz(3, 0x1234, 16, false)?,
            encoder::movz(3, 0xabcd, 48, true)?,
            encoder::movk(4, 0x5678, 0, false)?,
            encoder::movk(4, 0x9876, 32, true)?,
            encoder::load(5, 6, 16380, false)?,
            encoder::load(5, 6, 32760, true)?,
            encoder::store(7, 8, 12, false)?,
            encoder::store(7, 8, 24, true)?,
            encoder::add(9, 10, 11, false)?,
            encoder::add(9, 10, 11, true)?,
            encoder::sub(9, 10, 11, false)?,
            encoder::sub(9, 10, 11, true)?,
            encoder::mul32(9, 10, 11)?,
            encoder::logic32(9, 10, 11, 0)?,
            encoder::logic32(9, 10, 11, 1)?,
            encoder::logic32(9, 10, 11, 2)?,
            encoder::shift32(9, 10, 11, false, false)?,
            encoder::shift32(9, 10, 11, true, false)?,
            encoder::shift32(9, 10, 11, true, true)?,
            encoder::divide32(9, 10, 11, true)?,
            encoder::divide32(9, 10, 11, false)?,
            encoder::msub32(9, 10, 11, 12)?,
            encoder::compare(10, 11, false)?,
            encoder::compare(10, 11, true)?,
            encoder::cset32(9, 0)?,
            encoder::cset32(9, 13)?,
            encoder::cbz(9, 3, false)?,
            encoder::cbz(9, -3, true)?,
            encoder::branch(5)?,
            encoder::branch(-5)?,
            encoder::branch_cond(0, 4)?,
            encoder::branch_cond(13, -4)?,
            encoder::ret(),
            encoder::negate32(9, 10)?,
            encoder::rotate_right32(9, 10, 11)?,
            encoder::clz32(4, 4)?,
            encoder::clz32(5, 6)?,
            encoder::clz32(31, 31)?,
            encoder::rbit32(4, 4)?,
            encoder::rbit32(5, 6)?,
            encoder::rbit32(31, 31)?,
        ];
        let expected = [
            0x52a24683, 0xd2f579a3, 0x728acf04, 0xf2d30ec4, 0xb97ffcc5, 0xf97ffcc5, 0xb9000d07,
            0xf9000d07, 0x0b0b0149, 0x8b0b0149, 0x4b0b0149, 0xcb0b0149, 0x1b0b7d49, 0x0a0b0149,
            0x2a0b0149, 0x4a0b0149, 0x1acb2149, 0x1acb2549, 0x1acb2949, 0x1acb0d49, 0x1acb0949,
            0x1b0bb149, 0x6b0b015f, 0xeb0b015f, 0x1a9f17e9, 0x1a9fc7e9, 0x34000069, 0xb4ffffa9,
            0x14000005, 0x17fffffb, 0x54000080, 0x54ffff8d, 0xd65f03c0, 0x4b0a03e9, 0x1acb2d49,
            0x5ac01084, 0x5ac010c5, 0x5ac013ff, 0x5ac00084, 0x5ac000c5, 0x5ac003ff,
        ];
        assert_eq!(actual, expected);
        Ok(())
    }
}

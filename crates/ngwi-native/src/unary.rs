/*!
整数一元操作在 w4 原地求值，仅使用 w5/w6 临时寄存器；逐字发射由编译器执行统一预算检查。
位计数使用逐层独立分组相加，最终乘法仅保留低三十二位，最高字节含全部位的计数。
*/
#![forbid(unsafe_code)]
pub(crate) mod generation {
    use crate::{encoding::encoder, NativeError, Unary};

    pub fn emit(
        operation: Unary,
        mut output: impl FnMut(Result<u32, NativeError>) -> Result<(), NativeError>,
    ) -> Result<(), NativeError> {
        match operation {
            Unary::Clz => output(encoder::clz32(4, 4))?,
            Unary::Ctz => {
                output(encoder::rbit32(4, 4))?;
                output(encoder::clz32(4, 4))?;
            }
            Unary::Popcnt => {
                output(encoder::movz(5, 0x5555, 0, false))?;
                output(encoder::movk(5, 0x5555, 16, false))?;
                output(encoder::movz(6, 1, 0, false))?;
                output(encoder::shift32(6, 4, 6, true, false))?;
                output(encoder::logic32(6, 6, 5, 0))?;
                output(encoder::sub(4, 4, 6, false))?;
                output(encoder::movz(5, 0x3333, 0, false))?;
                output(encoder::movk(5, 0x3333, 16, false))?;
                output(encoder::movz(6, 2, 0, false))?;
                output(encoder::shift32(6, 4, 6, true, false))?;
                output(encoder::logic32(6, 6, 5, 0))?;
                output(encoder::logic32(4, 4, 5, 0))?;
                output(encoder::add(4, 4, 6, false))?;
                output(encoder::movz(6, 4, 0, false))?;
                output(encoder::shift32(6, 4, 6, true, false))?;
                output(encoder::add(4, 4, 6, false))?;
                output(encoder::movz(5, 0x0f0f, 0, false))?;
                output(encoder::movk(5, 0x0f0f, 16, false))?;
                output(encoder::logic32(4, 4, 5, 0))?;
                output(encoder::movz(5, 0x0101, 0, false))?;
                output(encoder::movk(5, 0x0101, 16, false))?;
                output(encoder::mul32(4, 4, 5))?;
                output(encoder::movz(6, 24, 0, false))?;
                output(encoder::shift32(4, 4, 6, true, false))?;
            }
        }
        Ok(())
    }
}

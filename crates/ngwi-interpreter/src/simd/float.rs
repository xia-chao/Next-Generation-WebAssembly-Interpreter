/*!
浮点向量复用独立标量语义；relaxed 选择规范确定性配置，不比较参考引擎的任意合法选择。
*/
pub(crate) mod floating {
    use crate::{
        floating::operations as scalar,
        floating_types::{FloatBinary, FloatUnary, NumericConversion},
        simd_error::SimdError,
        simd_lanes::lanes,
        Value,
    };
    pub fn read(vector: &[u8; 16], index: usize, width: usize) -> Result<Value, SimdError> {
        let bits = lanes::read(vector, index, width)?;
        Ok(match width {
            4 => Value::F32(f32::from_bits(
                u32::try_from(bits).map_err(|_| SimdError::InvalidOperand)?,
            )),
            8 => Value::F64(f64::from_bits(bits)),
            _ => return Err(SimdError::InvalidOperand),
        })
    }
    pub fn write(
        vector: &mut [u8; 16],
        index: usize,
        width: usize,
        value: Value,
    ) -> Result<(), SimdError> {
        let bits = match value {
            Value::F32(v) => u64::from(v.to_bits()),
            Value::F64(v) => v.to_bits(),
            Value::I32(v) => u64::from(u32::from_le_bytes(v.to_le_bytes())),
            Value::I64(v) => u64::from_le_bytes(v.to_le_bytes()),
            _ => return Err(SimdError::InvalidOperand),
        };
        lanes::write(vector, index, width, bits)
    }
    pub fn unary(op: FloatUnary, value: [u8; 16], width: usize) -> Result<[u8; 16], SimdError> {
        let mut result = [0; 16];
        lanes::mask(width)?;
        for index in 0..16 / width {
            let result_value = scalar::unary(op, read(&value, index, width)?)
                .map_err(|_| SimdError::InvalidOperand)?;
            write(&mut result, index, width, result_value)?;
        }
        Ok(result)
    }
    pub fn binary(
        op: FloatBinary,
        left: [u8; 16],
        right: [u8; 16],
        width: usize,
    ) -> Result<[u8; 16], SimdError> {
        let mut result = [0; 16];
        let mask = lanes::mask(width)?;
        for index in 0..16 / width {
            let value = scalar::binary(op, read(&left, index, width)?, read(&right, index, width)?)
                .map_err(|_| SimdError::InvalidOperand)?;
            if let Value::I32(v) = value {
                lanes::write(&mut result, index, width, if v == 0 { 0 } else { mask })?;
            } else {
                write(&mut result, index, width, value)?;
            }
        }
        Ok(result)
    }
    pub fn pseudo(
        left: [u8; 16],
        right: [u8; 16],
        width: usize,
        maximum: bool,
    ) -> Result<[u8; 16], SimdError> {
        let mut result = [0; 16];
        lanes::mask(width)?;
        for index in 0..16 / width {
            let a = read(&left, index, width)?;
            let b = read(&right, index, width)?;
            let test = scalar::binary(
                FloatBinary::Lt,
                if maximum { a } else { b },
                if maximum { b } else { a },
            )
            .map_err(|_| SimdError::InvalidOperand)?;
            write(
                &mut result,
                index,
                width,
                if test == Value::I32(1) { b } else { a },
            )?;
        }
        Ok(result)
    }
    pub fn ternary(
        left: [u8; 16],
        right: [u8; 16],
        add: [u8; 16],
        width: usize,
        negative: bool,
    ) -> Result<[u8; 16], SimdError> {
        let mut result = [0; 16];
        lanes::mask(width)?;
        for index in 0..16 / width {
            let a = read(&left, index, width)?;
            let b = read(&right, index, width)?;
            let c = read(&add, index, width)?;
            let a = if negative {
                scalar::unary(FloatUnary::Neg, a).map_err(|_| SimdError::InvalidOperand)?
            } else {
                a
            };
            let product =
                scalar::binary(FloatBinary::Mul, a, b).map_err(|_| SimdError::InvalidOperand)?;
            let sum = scalar::binary(FloatBinary::Add, product, c)
                .map_err(|_| SimdError::InvalidOperand)?;
            write(&mut result, index, width, sum)?;
        }
        Ok(result)
    }
    pub fn convert(
        op: NumericConversion,
        value: [u8; 16],
        source_width: usize,
        target_width: usize,
        integer_input: bool,
    ) -> Result<[u8; 16], SimdError> {
        let mut result = [0; 16];
        lanes::mask(source_width)?;
        lanes::mask(target_width)?;
        let count = (16 / source_width).min(16 / target_width);
        for index in 0..count {
            let input = if integer_input {
                Value::I32(i32::from_le_bytes(
                    u32::try_from(lanes::read(&value, index, source_width)?)
                        .map_err(|_| SimdError::InvalidOperand)?
                        .to_le_bytes(),
                ))
            } else {
                read(&value, index, source_width)?
            };
            let output = scalar::convert(op, input).map_err(|_| SimdError::InvalidOperand)?;
            write(&mut result, index, target_width, output)?;
        }
        Ok(result)
    }
}

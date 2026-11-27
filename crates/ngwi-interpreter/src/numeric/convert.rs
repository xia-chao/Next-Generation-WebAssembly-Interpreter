/*!
整数计数和位宽转换独立于算术；窄化通过低位字节完成，符号扩展使用具名整数转换。
*/
pub(crate) mod conversions {
    use crate::{
        types::{IntegerConversion, IntegerUnary},
        InterpreterError as Error, Value,
    };

    pub fn unary32(op: IntegerUnary, value: i32) -> i32 {
        let count = match op {
            IntegerUnary::Clz => value.leading_zeros(),
            IntegerUnary::Ctz => value.trailing_zeros(),
            IntegerUnary::Popcnt => value.count_ones(),
        };
        i32::from_ne_bytes(count.to_ne_bytes())
    }
    pub fn unary64(op: IntegerUnary, value: i64) -> i64 {
        i64::from(match op {
            IntegerUnary::Clz => value.leading_zeros(),
            IntegerUnary::Ctz => value.trailing_zeros(),
            IntegerUnary::Popcnt => value.count_ones(),
        })
    }
    pub fn convert(op: IntegerConversion, value: Value) -> Result<Value, Error> {
        match (op, value) {
            (IntegerConversion::I32WrapI64, Value::I64(value)) => {
                let b = value.to_le_bytes();
                Ok(Value::I32(i32::from_le_bytes([b[0], b[1], b[2], b[3]])))
            }
            (IntegerConversion::I64ExtendI32S, Value::I32(value)) => {
                Ok(Value::I64(i64::from(value)))
            }
            (IntegerConversion::I64ExtendI32U, Value::I32(value)) => Ok(Value::I64(i64::from(
                u32::from_ne_bytes(value.to_ne_bytes()),
            ))),
            (IntegerConversion::I32Extend8S, Value::I32(value)) => {
                Ok(Value::I32(i32::from(i8::from_le_bytes([
                    value.to_le_bytes()[0]
                ]))))
            }
            (IntegerConversion::I32Extend16S, Value::I32(value)) => {
                let b = value.to_le_bytes();
                Ok(Value::I32(i32::from(i16::from_le_bytes([b[0], b[1]]))))
            }
            (IntegerConversion::I64Extend8S, Value::I64(value)) => {
                Ok(Value::I64(i64::from(i8::from_le_bytes([
                    value.to_le_bytes()[0]
                ]))))
            }
            (IntegerConversion::I64Extend16S, Value::I64(value)) => {
                let b = value.to_le_bytes();
                Ok(Value::I64(i64::from(i16::from_le_bytes([b[0], b[1]]))))
            }
            (IntegerConversion::I64Extend32S, Value::I64(value)) => {
                let b = value.to_le_bytes();
                Ok(Value::I64(i64::from(i32::from_le_bytes([
                    b[0], b[1], b[2], b[3],
                ]))))
            }
            _ => Err(Error::Invariant("integer conversion operand")),
        }
    }
}

/*!
常量表达式先由规范验证，再在实例中求值；垃圾回收构造共享实例对象身份。
*/
pub(crate) mod constants {
    use crate::{
        numeric::integer,
        numeric64::integer64,
        store_types::Execution,
        types::{ConstantInstruction, IntegerBinary},
        InterpreterError as Error, Value,
    };
    use wasmparser::{ConstExpr, Operator};

    pub fn decode(expr: ConstExpr<'_>) -> Result<Vec<ConstantInstruction>, Error> {
        let mut reader = expr.get_operators_reader();
        let mut code = Vec::with_capacity(reader.get_binary_reader().bytes_remaining());
        while !reader.eof() {
            let (op, offset) = reader.read_with_offset()?;
            code.push(match op {
                Operator::I32Const { value } => ConstantInstruction::Value(Value::I32(value)),
                Operator::I64Const { value } => ConstantInstruction::Value(Value::I64(value)),
                Operator::F32Const { value } => {
                    ConstantInstruction::Value(Value::F32(f32::from_bits(value.bits())))
                }
                Operator::F64Const { value } => {
                    ConstantInstruction::Value(Value::F64(f64::from_bits(value.bits())))
                }
                Operator::GlobalGet { global_index } => {
                    ConstantInstruction::GlobalGet(global_index)
                }
                Operator::RefNull { hty } => ConstantInstruction::Value(Value::Ref(
                    crate::ReferenceValue::Null(crate::type_decode::decoding::heap_type(hty)?),
                )),
                Operator::RefFunc { function_index } => {
                    ConstantInstruction::RefFunc(function_index)
                }
                Operator::V128Const { value } => {
                    ConstantInstruction::Value(Value::V128(*value.bytes()))
                }
                Operator::I32Add => ConstantInstruction::I32(IntegerBinary::Add),
                Operator::I32Sub => ConstantInstruction::I32(IntegerBinary::Sub),
                Operator::I32Mul => ConstantInstruction::I32(IntegerBinary::Mul),
                Operator::I64Add => ConstantInstruction::I64(IntegerBinary::Add),
                Operator::I64Sub => ConstantInstruction::I64(IntegerBinary::Sub),
                Operator::I64Mul => ConstantInstruction::I64(IntegerBinary::Mul),
                Operator::End => break,
                _ => match crate::gc_decode::decoding::decode(&op)? {
                    Some(operation) => ConstantInstruction::Gc(operation),
                    None => {
                        return Err(Error::Unsupported {
                            feature: "constant expression",
                            offset: Some(
                                usize::try_from(offset)
                                    .map_err(|_| Error::Resource("byte position"))?,
                            ),
                        })
                    }
                },
            });
        }
        Ok(code)
    }

    impl Execution<'_, '_> {
        pub(crate) fn evaluate_constant(
            &mut self,
            code: &[ConstantInstruction],
        ) -> Result<Value, Error> {
            let mut stack = Vec::with_capacity(code.len());
            for instruction in code {
                match *instruction {
                    ConstantInstruction::Value(value) => stack.push(value),
                    ConstantInstruction::RefFunc(index) => stack.push(Value::Ref(
                        crate::ReferenceValue::Function(self.function_address(index)?),
                    )),
                    ConstantInstruction::GlobalGet(index) => stack.push(
                        self.store
                            .globals
                            .get(self.global_index(index)?)
                            .ok_or(Error::Invariant("constant global"))?
                            .value,
                    ),
                    ConstantInstruction::I32(op) => {
                        let rhs = stack.pop().ok_or(Error::Invariant("constant rhs"))?;
                        let lhs = stack.pop().ok_or(Error::Invariant("constant lhs"))?;
                        let (Value::I32(lhs), Value::I32(rhs)) = (lhs, rhs) else {
                            return Err(Error::Invariant("constant i32"));
                        };
                        stack.push(Value::I32(
                            integer::evaluate(op, lhs, rhs).map_err(Error::Instantiation)?,
                        ));
                    }
                    ConstantInstruction::I64(op) => {
                        let rhs = stack.pop().ok_or(Error::Invariant("constant rhs"))?;
                        let lhs = stack.pop().ok_or(Error::Invariant("constant lhs"))?;
                        let (Value::I64(lhs), Value::I64(rhs)) = (lhs, rhs) else {
                            return Err(Error::Invariant("constant i64"));
                        };
                        stack
                            .push(integer64::evaluate(op, lhs, rhs).map_err(Error::Instantiation)?);
                    }
                    ConstantInstruction::Gc(operation) => {
                        /*
                        合法常量构造不处于函数帧；任何 trap 都转为实例化错误，不伪造函数位置。
                        */
                        self.gc_instruction(operation, &mut stack, u32::MAX, usize::MAX)
                            .map_err(|error| match error {
                                Error::Trap { kind, .. } => Error::Instantiation(kind),
                                other => other,
                            })?;
                    }
                }
            }
            if stack.len() != 1 {
                return Err(Error::Invariant("constant result"));
            }
            stack.pop().ok_or(Error::Invariant("constant value"))
        }
    }
}

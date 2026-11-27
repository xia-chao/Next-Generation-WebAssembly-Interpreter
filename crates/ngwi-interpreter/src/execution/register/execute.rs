/*!
带类型寄存器执行；操作数和分支在翻译时闭合，燃料与资源策略仍按每条原指令执行。
*/
pub(crate) mod machine {
    use super::super::types::{Operation, Program};
    use crate::{numeric::convert::conversions, InterpreterError as Error, Limits, Trap, Value};

    /**
    槽位由翻译器的可达栈高度闭合；保留安全索引和原始陷阱位置，不取消动态限额检查。
    */
    pub fn run(
        program: &Program,
        args: &[Value],
        limits: &Limits,
        fuel: &mut u64,
        function: u32,
    ) -> Result<Vec<Value>, Error> {
        let mut registers = vec![0i32; program.slots];
        for (slot, value) in registers.iter_mut().zip(args) {
            let Value::I32(value) = value else {
                return Err(Error::Signature);
            };
            *slot = *value;
        }
        let mut pc = 0;
        while let Some(instruction) = program.code.get(pc) {
            let Some(remaining) = fuel.checked_sub(1) else {
                return Err(Error::Resource("fuel"));
            };
            *fuel = remaining;
            let mut next = pc + 1;
            let mut height = instruction.stack_after;
            match instruction.operation {
                Operation::Constant { destination, value }
                | Operation::ConstantBinary {
                    destination, value, ..
                } => registers[destination] = value,
                Operation::Copy {
                    source,
                    destination,
                }
                | Operation::CopyBinary {
                    source,
                    destination,
                    ..
                } => registers[destination] = registers[source],
                Operation::Binary {
                    operation,
                    lhs,
                    rhs,
                } => {
                    registers[lhs] =
                        operation(registers[lhs], registers[rhs]).map_err(|kind| Error::Trap {
                            kind,
                            function,
                            offset: instruction.offset,
                        })?;
                }
                Operation::Unary { operation, value } => {
                    registers[value] = conversions::unary32(operation, registers[value])
                }
                Operation::Eqz(value) => registers[value] = i32::from(registers[value] == 0),
                Operation::Select {
                    lhs,
                    rhs,
                    condition,
                } => {
                    registers[lhs] = if registers[condition] != 0 {
                        registers[lhs]
                    } else {
                        registers[rhs]
                    };
                }
                Operation::Enter { labels_before } => {
                    if labels_before > limits.max_stack_values {
                        return Err(Error::Resource("control labels"));
                    }
                }
                Operation::Transfer(branch) => {
                    registers.copy_within(
                        branch.source..branch.source + branch.arity,
                        branch.destination,
                    );
                    next = branch.target;
                }
                Operation::BranchIf { condition, taken } => {
                    if registers[condition] != 0 {
                        registers.copy_within(
                            taken.source..taken.source + taken.arity,
                            taken.destination,
                        );
                        next = taken.target;
                        height = taken.height;
                    }
                }
                #[cfg(feature = "native-jit")]
                Operation::If { .. } | Operation::BranchTable { .. } => {
                    return Err(Error::Invariant(
                        "native-only instruction in register interpreter",
                    ))
                }
                Operation::Noop => {}
                Operation::Unreachable => {
                    return Err(Error::Trap {
                        kind: Trap::Unreachable,
                        function,
                        offset: instruction.offset,
                    })
                }
            }
            /*
            中间栈限额和第二条燃料检查优先于算术陷阱；限额不足时仍走原第二条记录。
            第二条记录保留原位置，分支若直接进入该处也继续独立执行。
            */
            if height <= limits.max_stack_values && *fuel > 0 {
                if let Operation::CopyBinary { tail, .. } | Operation::ConstantBinary { tail, .. } =
                    instruction.operation
                {
                    *fuel -= 1;
                    registers[tail.lhs] =
                        (tail.operation)(registers[tail.lhs], registers[tail.rhs]).map_err(
                            |kind| Error::Trap {
                                kind,
                                function,
                                offset: tail.offset,
                            },
                        )?;
                    height = tail.stack_after;
                    next += 1;
                }
            }
            if height > limits.max_stack_values {
                return Err(Error::Resource("operand values"));
            }
            pc = next;
        }
        Ok(registers
            .iter()
            .skip(program.locals)
            .take(program.results)
            .copied()
            .map(Value::I32)
            .collect())
    }
}

/*!
显式编译纯整数叶函数，保持完整解释器默认路径；原生退出映射回既有具名错误契约。
*/
use crate::{
    types::{Export, IntegerBinary},
    InterpreterError as Error, Limits, Module, Trap, Value,
};
use ngwi_native::{
    Binary, CompiledFunction, NativeError, Operation, Program, Status, Step, Transfer,
};

pub mod preparation {
    use super::*;
    use crate::execution::register::{translate::compiler, types::Operation as Register};

    fn binary(operation: IntegerBinary) -> Binary {
        match operation {
            IntegerBinary::Add => Binary::Add,
            IntegerBinary::Sub => Binary::Sub,
            IntegerBinary::Mul => Binary::Mul,
            IntegerBinary::DivS => Binary::DivS,
            IntegerBinary::DivU => Binary::DivU,
            IntegerBinary::RemS => Binary::RemS,
            IntegerBinary::RemU => Binary::RemU,
            IntegerBinary::And => Binary::And,
            IntegerBinary::Or => Binary::Or,
            IntegerBinary::Xor => Binary::Xor,
            IntegerBinary::Shl => Binary::Shl,
            IntegerBinary::ShrS => Binary::ShrS,
            IntegerBinary::ShrU => Binary::ShrU,
            IntegerBinary::Rotl => Binary::Rotl,
            IntegerBinary::Rotr => Binary::Rotr,
            IntegerBinary::Eq => Binary::Eq,
            IntegerBinary::Ne => Binary::Ne,
            IntegerBinary::LtS => Binary::LtS,
            IntegerBinary::LtU => Binary::LtU,
            IntegerBinary::GtS => Binary::GtS,
            IntegerBinary::GtU => Binary::GtU,
            IntegerBinary::LeS => Binary::LeS,
            IntegerBinary::LeU => Binary::LeU,
            IntegerBinary::GeS => Binary::GeS,
            IntegerBinary::GeU => Binary::GeU,
        }
    }
    fn transfer(v: crate::execution::register::types::Transfer) -> Transfer {
        Transfer {
            target: v.target,
            source: v.source,
            destination: v.destination,
            arity: v.arity,
            height: v.height,
        }
    }

    fn native_error(error: NativeError) -> Error {
        match error {
            NativeError::Arguments => Error::Signature,
            _ => Error::Native(error),
        }
    }

    impl Module {
        /**
        首个候选只发布无实例实体的叶函数；有导入、start 或非整数操作时整体拒绝，
        不能绕过初始化副作用直接执行，也不把拒绝解释成缺少热点。
        */
        pub fn compile_native(
            &self,
            export: &str,
            budget_bytes: usize,
        ) -> Result<Option<super::super::native_types::NativeFunction>, Error> {
            if !self.imports.is_empty()
                || self.start.is_some()
                || !self.memories.is_empty()
                || !self.globals.is_empty()
                || !self.tables.is_empty()
                || !self.data.is_empty()
                || !self.elements.is_empty()
                || !self.tags.is_empty()
            {
                return Ok(None);
            }
            let Export::Function(index) = self
                .exports
                .get(export)
                .ok_or_else(|| Error::MissingExport(export.to_owned()))?
            else {
                return Ok(None);
            };
            let definition =
                usize::try_from(*index).map_err(|_| Error::Resource("function index"))?;
            let function = self
                .functions
                .get(definition)
                .ok_or(Error::Invariant("native function"))?;
            let signature = self.signature(function.signature)?;
            let Some(lowered) = compiler::native(function, signature) else {
                return Ok(None);
            };
            let mut code = Vec::with_capacity(lowered.code.len());
            for step in lowered.code {
                let operation = match step.operation {
                    Register::Constant { destination, value } => {
                        Operation::Constant { destination, value }
                    }
                    Register::Copy {
                        source,
                        destination,
                    } => Operation::Copy {
                        source,
                        destination,
                    },
                    Register::Binary {
                        operation,
                        lhs,
                        rhs,
                    } => Operation::Binary {
                        operation: binary(operation),
                        lhs,
                        rhs,
                    },
                    Register::Eqz(slot) => Operation::Eqz(slot),
                    Register::Select {
                        lhs,
                        rhs,
                        condition,
                    } => Operation::Select {
                        lhs,
                        rhs,
                        condition,
                    },
                    Register::Enter { labels_before } => Operation::Enter { labels_before },
                    Register::Transfer(v) => Operation::Transfer(transfer(v)),
                    Register::BranchIf { condition, taken } => Operation::BranchIf {
                        condition,
                        taken: transfer(taken),
                    },
                    Register::If {
                        condition,
                        labels_before,
                        alternative,
                    } => Operation::If {
                        condition,
                        labels_before,
                        alternative,
                    },
                    Register::BranchTable { selector, table } => {
                        Operation::BranchTable { selector, table }
                    }
                    Register::Noop => Operation::Noop,
                    Register::Unreachable => Operation::Unreachable,
                    Register::Unary { operation, value } => Operation::Unary {
                        operation: match operation {
                            crate::types::IntegerUnary::Clz => ngwi_native::Unary::Clz,
                            crate::types::IntegerUnary::Ctz => ngwi_native::Unary::Ctz,
                            crate::types::IntegerUnary::Popcnt => ngwi_native::Unary::Popcnt,
                        },
                        value,
                    },
                    #[cfg(feature = "register-interpreter")]
                    Register::CopyBinary { .. } | Register::ConstantBinary { .. } => {
                        return Ok(None)
                    }
                };
                code.push(Step {
                    operation,
                    offset: step.offset,
                    stack_after: step.stack_after,
                });
            }
            let program = Program {
                code,
                parameters: signature.params.len(),
                locals: lowered.locals,
                slots: lowered.slots,
                results: lowered.results,
                branch_tables: lowered
                    .branch_tables
                    .into_iter()
                    .map(|table| table.into_iter().map(transfer).collect())
                    .collect(),
            };
            let compiled =
                CompiledFunction::compile(&program, budget_bytes).map_err(native_error)?;
            Ok(Some(super::super::native_types::NativeFunction {
                compiled,
                function: *index,
            }))
        }
    }

    impl super::super::native_types::NativeFunction {
        pub fn code_bytes(&self) -> usize {
            self.compiled.code_bytes()
        }
        pub fn mapped_bytes(&self) -> usize {
            self.compiled.mapped_bytes()
        }
        /**
        执行契约返回实际剩余燃料与具名原生退出状态。
        */
        pub fn invoke_state(
            &self,
            args: &[Value],
            limits: Limits,
        ) -> Result<ngwi_native::Exit, Error> {
            if limits.max_call_depth == 0 {
                return Err(Error::Resource("call depth"));
            }
            let parameters = args
                .iter()
                .map(|v| match *v {
                    Value::I32(value) => Ok(value),
                    _ => Err(Error::Signature),
                })
                .collect::<Result<Vec<_>, _>>()?;
            self.compiled
                .invoke(&parameters, limits.fuel, limits.max_stack_values)
                .map_err(native_error)
        }
        pub fn invoke(&self, args: &[Value], limits: Limits) -> Result<Vec<Value>, Error> {
            let exit = self.invoke_state(args, limits)?;
            let kind = match exit.status {
                Status::Returned => return Ok(exit.results.into_iter().map(Value::I32).collect()),
                Status::Fuel => return Err(Error::Resource("fuel")),
                Status::OperandLimit => return Err(Error::Resource("operand values")),
                Status::LabelLimit => return Err(Error::Resource("control labels")),
                Status::Unreachable => Trap::Unreachable,
                Status::DivisionByZero => Trap::IntegerDivisionByZero,
                Status::IntegerOverflow => Trap::IntegerOverflow,
            };
            Err(Error::Trap {
                kind,
                function: self.function,
                offset: exit.offset,
            })
        }
        pub fn close(self) -> Result<(), Error> {
            self.compiled.close().map_err(native_error)
        }
    }
}

#[cfg(test)]
mod tests;

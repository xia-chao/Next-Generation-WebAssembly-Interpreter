/*!
自有值栈与函数调用执行；不可执行尚未支持的模块，位置来自原始 Wasm 指令偏移。
*/
use crate::{
    control::labels,
    floating::operations as floating,
    floating_error::FloatingError,
    integer_convert::conversions,
    numeric::integer,
    numeric64::integer64,
    simd::execution as simd,
    store_types::{Execution, FunctionEntity},
    types::{ControlKind, FrameResult, FrameState, Instruction, Label},
    InterpreterError as Error, Limits, ReferenceValue, Trap, Value, ValueType,
};

impl Execution<'_, '_> {
    fn zero(ty: ValueType) -> Option<Value> {
        match ty {
            ValueType::I32 => Some(Value::I32(0)),
            ValueType::I64 => Some(Value::I64(0)),
            ValueType::F32 => Some(Value::F32(0.0)),
            ValueType::F64 => Some(Value::F64(0.0)),
            ValueType::V128 => Some(Value::V128([0; 16])),
            ValueType::Ref(reference) if reference.nullable => {
                Some(Value::Ref(ReferenceValue::Null(reference.kind)))
            }
            ValueType::Ref(_) => None,
        }
    }
    pub(crate) fn pop(stack: &mut Vec<Value>) -> Result<Value, Error> {
        /*
        成功弹栈不准备未使用的回退错误，空栈仍返回同一具名错误。
        */
        let Some(value) = stack.pop() else {
            return Err(Error::Invariant("operand stack"));
        };
        Ok(value)
    }
    pub(crate) fn i32(stack: &mut Vec<Value>) -> Result<i32, Error> {
        match Self::pop(stack)? {
            Value::I32(value) => Ok(value),
            _ => Err(Error::Invariant("i32 operand")),
        }
    }
    pub(crate) fn i64(stack: &mut Vec<Value>) -> Result<i64, Error> {
        match Self::pop(stack)? {
            Value::I64(value) => Ok(value),
            _ => Err(Error::Invariant("i64 operand")),
        }
    }
    pub(crate) fn local(index: u32) -> Result<usize, Error> {
        usize::try_from(index).map_err(|_| Error::Resource("local index"))
    }
    pub(crate) fn call(
        &mut self,
        index: u32,
        args: &[Value],
        limits: &Limits,
        fuel: &mut u64,
        depth: usize,
    ) -> Result<Vec<Value>, Error> {
        let mut callee = index;
        let mut tail_arguments: Option<Vec<Value>> = None;
        /*
        只有普通子调用需要保存父帧；首次出现时才预留有界容量，叶函数与尾调用不提前分配。
        */
        let mut parents: Vec<FrameState> = Vec::with_capacity(0);
        let mut resume = None;
        loop {
            let arguments = tail_arguments.as_deref().unwrap_or(args);
            match self.frame(
                callee,
                arguments,
                limits,
                fuel,
                depth + parents.len(),
                resume.take(),
            ) {
                Ok(FrameResult::Returned(values)) => {
                    let Some(mut parent) = parents.pop() else {
                        return Ok(values);
                    };
                    /*
                    父栈没有缓冲区时接收非空结果容器；已有容量与零结果继续原回填路径。
                    */
                    if parent.stack.capacity() == 0 && !values.is_empty() {
                        parent.stack = values;
                    } else {
                        parent.stack.extend(values);
                    }
                    if parent.stack.len() > limits.max_stack_values {
                        return Err(Error::Resource("operand values"));
                    }
                    callee = parent.function;
                    resume = Some(parent);
                }
                Ok(FrameResult::Tail {
                    callee: next,
                    arguments,
                }) => {
                    callee = next;
                    tail_arguments = Some(arguments);
                }
                Ok(FrameResult::Call {
                    callee: next,
                    arguments,
                    continuation,
                }) => {
                    let additional = if parents.capacity() == 0 {
                        limits.max_call_depth.saturating_sub(depth).min(64)
                    } else {
                        1
                    };
                    parents
                        .try_reserve(additional)
                        .map_err(|_| Error::Resource("call frames"))?;
                    parents.push(continuation);
                    callee = next;
                    tail_arguments = Some(arguments);
                }
                Err(mut error) => loop {
                    let Some(mut parent) = parents.pop() else {
                        return Err(error);
                    };
                    self.instance = parent.instance;
                    let function_index = match self
                        .store
                        .functions
                        .get(Self::local(parent.function)?)
                        .ok_or(Error::InvalidAddress("parent function"))?
                    {
                        FunctionEntity::Wasm { definition, .. } => Self::local(*definition)?,
                        _ => return Err(Error::Invariant("parent Wasm function")),
                    };
                    let function = self
                        .module()?
                        .functions
                        .get(function_index)
                        .ok_or(Error::Invariant("exception parent function"))?;
                    match self.catch_exception(
                        error,
                        function,
                        &mut parent.labels,
                        &mut parent.stack,
                    ) {
                        Ok(pc) => {
                            parent.pc = pc;
                            callee = parent.function;
                            resume = Some(parent);
                            break;
                        }
                        Err(unmatched) => error = unmatched,
                    }
                },
            }
        }
    }
    fn frame(
        &mut self,
        index: u32,
        args: &[Value],
        limits: &Limits,
        fuel: &mut u64,
        depth: usize,
        resume: Option<FrameState>,
    ) -> Result<FrameResult, Error> {
        if depth >= limits.max_call_depth {
            return Err(Error::Resource("call depth"));
        }
        let (owner, definition) = match self
            .store
            .functions
            .get(Self::local(index)?)
            .ok_or(Error::InvalidAddress("function"))?
        {
            FunctionEntity::Wasm {
                owner, definition, ..
            } => (*owner, *definition),
            FunctionEntity::Host { host, ty } => {
                let signature = self.store.types.signature(*ty)?;
                if args.len() != signature.params.len()
                    || !args
                        .iter()
                        .zip(&signature.params)
                        .all(|(value, ty)| self.store.matches_value(*value, *ty))
                {
                    return Err(Error::Host(crate::HostError::WrongArguments));
                }
                let results = (host.callback)(args)?;
                if results.len() != signature.results.len()
                    || !results
                        .iter()
                        .zip(&signature.results)
                        .all(|(value, ty)| self.store.matches_value(*value, *ty))
                {
                    return Err(Error::Host(crate::HostError::WrongResults));
                }
                return Ok(FrameResult::Returned(results));
            }
        };
        self.instance = owner;
        let module = self.module()?;
        let function = module
            .functions
            .get(Self::local(definition)?)
            .ok_or(Error::Invariant("function index"))?;
        let signature = module.signature(function.signature)?;
        if resume.is_none()
            && (args.len() != signature.params.len()
                || !args
                    .iter()
                    .zip(&signature.params)
                    .all(|(value, ty)| self.matches_value(*value, *ty)))
        {
            return Err(Error::Signature);
        }
        #[cfg(feature = "register-interpreter")]
        if resume.is_none() {
            if let Some(program) = &function.register {
                return super::register::execute::machine::run(program, args, limits, fuel, index)
                    .map(FrameResult::Returned);
            }
        }
        let (mut locals, mut stack, mut labels, mut pc) = if let Some(state) = resume {
            (state.locals, state.stack, state.labels, state.pc)
        } else {
            /*
            纯参数帧保持原收集路径；有声明槽时按总数预留，避免追加声明槽扩容。
            */
            let locals = if function.locals.is_empty() {
                args.iter().copied().map(Some).collect::<Vec<_>>()
            } else {
                let local_count = args
                    .len()
                    .checked_add(function.locals.len())
                    .ok_or(Error::Resource("local values"))?;
                let mut locals = Vec::with_capacity(local_count);
                locals.extend(args.iter().copied().map(Some));
                locals.extend(function.locals.iter().copied().map(Self::zero));
                locals
            };
            /*
            无控制块且无标签分支时，函数根标签由签名和终止位置隐式表示，避免单独堆分配。
            */
            let mut labels = Vec::with_capacity(if function.implicit_function_label {
                0
            } else {
                function
                    .controls
                    .len()
                    .min(limits.max_stack_values)
                    .saturating_add(1)
            });
            if !function.implicit_function_label {
                labels.push(Label {
                    handler: None,
                    kind: ControlKind::Function,
                    base: 0,
                    branch_arity: signature.results.len(),
                    results: signature.results.len(),
                    branch_pc: function.code.len(),
                });
            }
            (locals, Vec::new(), labels, 0)
        };
        while let Some(instruction) = function.code.get(pc) {
            let Some(remaining) = fuel.checked_sub(1) else {
                return Err(Error::Resource("fuel"));
            };
            *fuel = remaining;
            let mut next = pc + 1;
            let mut tail_result = None;
            let mut subcall = None;
            let step = (|| -> Result<(), Error> {
                match instruction.operation {
                    Instruction::Gc(operation) => {
                        self.gc_instruction(operation, &mut stack, index, instruction.offset)?
                    }
                    Instruction::Throw(tag) => {
                        self.throw_tag(tag, &mut stack, index, instruction.offset)?
                    }
                    Instruction::ThrowRef => {
                        self.throw_reference(&mut stack, index, instruction.offset)?
                    }
                    Instruction::RefNull(kind) => {
                        stack.push(Value::Ref(ReferenceValue::Null(kind)))
                    }
                    Instruction::RefFunc(function) => stack.push(Value::Ref(
                        ReferenceValue::Function(self.function_address(function)?),
                    )),
                    Instruction::RefIsNull => {
                        let value = Self::pop(&mut stack)?;
                        let Value::Ref(reference) = value else {
                            return Err(Error::Invariant("reference operand"));
                        };
                        stack.push(Value::I32(i32::from(matches!(
                            reference,
                            ReferenceValue::Null(_)
                        ))));
                    }
                    Instruction::RefAsNonNull => {
                        let value = *stack.last().ok_or(Error::Invariant("reference operand"))?;
                        if matches!(value, Value::Ref(ReferenceValue::Null(_))) {
                            return Err(Error::Trap {
                                kind: Trap::NullReference,
                                function: index,
                                offset: instruction.offset,
                            });
                        }
                    }
                    Instruction::BrOnNull(depth) => {
                        let value = Self::pop(&mut stack)?;
                        if matches!(value, Value::Ref(ReferenceValue::Null(_))) {
                            next = labels::branch(&mut labels, &mut stack, depth)?;
                        } else {
                            stack.push(value);
                        }
                    }
                    Instruction::BrOnNonNull(depth) => {
                        let value = Self::pop(&mut stack)?;
                        if !matches!(value, Value::Ref(ReferenceValue::Null(_))) {
                            stack.push(value);
                            next = labels::branch(&mut labels, &mut stack, depth)?;
                        }
                    }
                    Instruction::BrOnCast {
                        depth,
                        source,
                        target,
                        fail,
                    } => {
                        let value = *stack
                            .last()
                            .ok_or(Error::Invariant("cast branch operand"))?;
                        if !self.matches_value(value, ValueType::Ref(source)) {
                            return Err(Error::Invariant("cast branch source"));
                        }
                        if self.matches_value(value, ValueType::Ref(target)) != fail {
                            next = labels::branch(&mut labels, &mut stack, depth)?;
                        }
                    }
                    operation @ (Instruction::TableGet(_)
                    | Instruction::TableSet(_)
                    | Instruction::TableSize(_)
                    | Instruction::TableGrow(_)
                    | Instruction::TableFill(_)
                    | Instruction::TableCopy { .. }
                    | Instruction::TableInit { .. }
                    | Instruction::ElementDrop(_)) => {
                        self.table_instruction(operation, &mut stack, index, instruction.offset)?
                    }
                    Instruction::Simd(operation) => simd::execute(operation, &mut stack)
                        .map_err(|_| Error::Invariant("SIMD operands"))?,
                    Instruction::FloatUnary(operation) => {
                        let value = Self::pop(&mut stack)?;
                        stack.push(floating::unary(operation, value).map_err(|error| {
                            Self::floating_error(error, index, instruction.offset)
                        })?);
                    }
                    Instruction::FloatBinary(operation) => {
                        let rhs = Self::pop(&mut stack)?;
                        let lhs = Self::pop(&mut stack)?;
                        stack.push(floating::binary(operation, lhs, rhs).map_err(|error| {
                            Self::floating_error(error, index, instruction.offset)
                        })?);
                    }
                    Instruction::NumericConvert(operation) => {
                        let value = Self::pop(&mut stack)?;
                        stack.push(floating::convert(operation, value).map_err(|error| {
                            Self::floating_error(error, index, instruction.offset)
                        })?);
                    }
                    Instruction::GlobalGet(global) => stack.push(
                        self.store
                            .globals
                            .get(self.global_index(global)?)
                            .ok_or(Error::Invariant("global get"))?
                            .value,
                    ),
                    Instruction::GlobalSet(global) => {
                        let value = Self::pop(&mut stack)?;
                        let global = self.global_index(global)?;
                        let definition = self
                            .store
                            .globals
                            .get(global)
                            .ok_or(Error::Invariant("global declaration"))?;
                        if !definition.mutable || !self.store.matches_value(value, definition.ty) {
                            return Err(Error::Invariant("global set type"));
                        }
                        self.store
                            .globals
                            .get_mut(global)
                            .ok_or(Error::Invariant("global set"))?
                            .value = value;
                    }
                    operation @ (Instruction::Load(..)
                    | Instruction::Store(..)
                    | Instruction::MemorySize(..)
                    | Instruction::MemoryGrow(..)
                    | Instruction::MemoryFill(..)
                    | Instruction::MemoryCopy { .. }
                    | Instruction::MemoryInit { .. }
                    | Instruction::DataDrop(..)
                    | Instruction::SimdMemory { .. }) => {
                        self.memory_instruction(operation, &mut stack, index, instruction.offset)?;
                    }
                    operation @ (Instruction::Enter(_) | Instruction::TryEnter(_)) => {
                        let (control, handler) = match operation {
                            Instruction::Enter(control) => (control, None),
                            Instruction::TryEnter(handler) => (
                                function
                                    .handlers
                                    .get(handler)
                                    .ok_or(Error::Invariant("exception handler"))?
                                    .control,
                                Some(handler),
                            ),
                            _ => return Err(Error::Invariant("control operation")),
                        };
                        let control = function
                            .controls
                            .get(control)
                            .ok_or(Error::Invariant("control index"))?;
                        let condition = if control.kind == ControlKind::If {
                            Self::i32(&mut stack)?
                        } else {
                            1
                        };
                        let base = stack
                            .len()
                            .checked_sub(control.parameters)
                            .ok_or(Error::Invariant("block parameters"))?;
                        if labels.len() > limits.max_stack_values {
                            return Err(Error::Resource("control labels"));
                        }
                        labels.push(Label {
                            handler,
                            kind: control.kind,
                            base,
                            branch_arity: if control.kind == ControlKind::Loop {
                                control.parameters
                            } else {
                                control.results
                            },
                            results: control.results,
                            branch_pc: if control.kind == ControlKind::Loop {
                                control.body
                            } else {
                                control.end + 1
                            },
                        });
                        if condition == 0 {
                            next = control.alternative.unwrap_or(control.end);
                        }
                    }
                    Instruction::Else => {
                        let label = labels.last().ok_or(Error::Invariant("else frame"))?;
                        if label.kind != ControlKind::If {
                            return Err(Error::Invariant("else kind"));
                        }
                        next = label
                            .branch_pc
                            .checked_sub(1)
                            .ok_or(Error::Invariant("else end"))?;
                    }
                    Instruction::Br(depth) => {
                        next = labels::branch(&mut labels, &mut stack, depth)?
                    }
                    Instruction::BrIf(depth) => {
                        if Self::i32(&mut stack)? != 0 {
                            next = labels::branch(&mut labels, &mut stack, depth)?;
                        }
                    }
                    Instruction::BrTable(table) => {
                        let selector = u32::from_ne_bytes(Self::i32(&mut stack)?.to_ne_bytes());
                        let table = function
                            .branch_tables
                            .get(table)
                            .ok_or(Error::Invariant("branch table"))?;
                        let selected = usize::try_from(selector)
                            .ok()
                            .and_then(|index| table.targets.get(index))
                            .copied()
                            .unwrap_or(table.default);
                        next = labels::branch(&mut labels, &mut stack, selected)?;
                    }
                    Instruction::Const(value) => stack.push(value),
                    Instruction::LocalGet(index) => {
                        /*
                        正常读取不准备未使用的错误，仍在通用步骤中处理失败与资源边界。
                        */
                        let Some(value) = locals.get(Self::local(index)?).copied().flatten() else {
                            return Err(Error::Invariant("uninitialized local"));
                        };
                        stack.push(value);
                    }
                    Instruction::LocalSet(index) => {
                        let value = Self::pop(&mut stack)?;
                        *locals
                            .get_mut(Self::local(index)?)
                            .ok_or(Error::Invariant("local set"))? = Some(value);
                    }
                    Instruction::LocalTee(index) => {
                        let value = *stack.last().ok_or(Error::Invariant("local tee"))?;
                        *locals
                            .get_mut(Self::local(index)?)
                            .ok_or(Error::Invariant("local tee index"))? = Some(value);
                    }
                    Instruction::Drop => {
                        Self::pop(&mut stack)?;
                    }
                    Instruction::Select => {
                        let condition = Self::i32(&mut stack)?;
                        let rhs = Self::pop(&mut stack)?;
                        let lhs = Self::pop(&mut stack)?;
                        stack.push(if condition != 0 { lhs } else { rhs });
                    }
                    Instruction::I32Eqz => {
                        let value = Self::i32(&mut stack)?;
                        stack.push(Value::I32(i32::from(value == 0)));
                    }
                    Instruction::I64Eqz => {
                        let value = Self::i64(&mut stack)?;
                        stack.push(Value::I32(i32::from(value == 0)));
                    }
                    Instruction::I32Unary(operation) => {
                        let value = Self::i32(&mut stack)?;
                        stack.push(Value::I32(conversions::unary32(operation, value)));
                    }
                    Instruction::I64Unary(operation) => {
                        let value = Self::i64(&mut stack)?;
                        stack.push(Value::I64(conversions::unary64(operation, value)));
                    }
                    Instruction::IntegerConvert(operation) => {
                        let value = Self::pop(&mut stack)?;
                        stack.push(conversions::convert(operation, value)?);
                    }
                    Instruction::I64Binary(operation) => {
                        let rhs = Self::i64(&mut stack)?;
                        let lhs = Self::i64(&mut stack)?;
                        stack.push(integer64::evaluate(operation, lhs, rhs).map_err(|kind| {
                            Error::Trap {
                                kind,
                                function: index,
                                offset: instruction.offset,
                            }
                        })?);
                    }
                    Instruction::I32Binary(operation) => {
                        let rhs = Self::i32(&mut stack)?;
                        let lhs = Self::i32(&mut stack)?;
                        let value =
                            integer::evaluate(operation, lhs, rhs).map_err(|kind| Error::Trap {
                                kind,
                                function: index,
                                offset: instruction.offset,
                            })?;
                        stack.push(Value::I32(value));
                    }
                    Instruction::Unreachable => {
                        return Err(Error::Trap {
                            kind: Trap::Unreachable,
                            function: index,
                            offset: instruction.offset,
                        })
                    }
                    Instruction::Nop => {}
                    operation @ (Instruction::Call(_)
                    | Instruction::TailCall(_)
                    | Instruction::CallIndirect { .. }
                    | Instruction::CallRef { .. }) => {
                        let (callee, tail) = match operation {
                            Instruction::Call(callee) => {
                                (self.function_address(callee)?.index, false)
                            }
                            Instruction::TailCall(callee) => {
                                (self.function_address(callee)?.index, true)
                            }
                            Instruction::CallIndirect {
                                table,
                                signature,
                                tail,
                            } => (
                                self.indirect_callee(
                                    table,
                                    signature,
                                    &mut stack,
                                    index,
                                    instruction.offset,
                                )?,
                                tail,
                            ),
                            Instruction::CallRef { signature, tail } => {
                                let reference = Self::pop(&mut stack)?;
                                (
                                    self.reference_callee(
                                        reference,
                                        signature,
                                        index,
                                        instruction.offset,
                                    )?,
                                    tail,
                                )
                            }
                            _ => return Err(Error::Invariant("call operation")),
                        };
                        let ty = match self
                            .store
                            .functions
                            .get(Self::local(callee)?)
                            .ok_or(Error::InvalidAddress("callee"))?
                        {
                            FunctionEntity::Wasm { ty, .. } | FunctionEntity::Host { ty, .. } => {
                                *ty
                            }
                        };
                        let count = self.store.types.signature(ty)?.params.len();
                        let first = stack
                            .len()
                            .checked_sub(count)
                            .ok_or(Error::Invariant("call arguments"))?;
                        if tail {
                            /*
                            尾调用不恢复父帧；参数占完整值栈时直接交出容器，带前缀的栈仍按原路径拆分。
                            */
                            tail_result = Some(FrameResult::Tail {
                                callee,
                                arguments: if first == 0 {
                                    std::mem::take(&mut stack)
                                } else {
                                    stack.split_off(first)
                                },
                            });
                            return Ok(());
                        }
                        subcall = Some((callee, stack.split_off(first)));
                    }
                    Instruction::Return => {
                        labels::transfer(&mut stack, 0, signature.results.len())?;
                        labels.clear();
                        next = function.code.len();
                    }
                    Instruction::End => match labels.pop() {
                        Some(label) => {
                            labels::transfer(&mut stack, label.base, label.results)?;
                            if label.kind == ControlKind::Function {
                                next = function.code.len();
                            }
                        }
                        None if function.implicit_function_label => {
                            labels::transfer(&mut stack, 0, signature.results.len())?;
                            next = function.code.len();
                        }
                        None => return Err(Error::Invariant("end label")),
                    },
                }
                Ok(())
            })();
            if let Some(result) = tail_result {
                return Ok(result);
            }
            if let Err(error) = step {
                next = self.catch_exception(error, function, &mut labels, &mut stack)?;
            }
            if let Some((callee, arguments)) = subcall {
                return Ok(FrameResult::Call {
                    callee,
                    arguments,
                    continuation: FrameState {
                        instance: self.instance,
                        function: index,
                        locals,
                        stack,
                        labels,
                        pc: next,
                    },
                });
            }
            if stack.len() > limits.max_stack_values {
                return Err(Error::Resource("operand values"));
            }
            pc = next;
        }
        if !labels.is_empty()
            || stack.len() != signature.results.len()
            || !stack
                .iter()
                .zip(&signature.results)
                .all(|(value, ty)| self.matches_value(*value, *ty))
        {
            return Err(Error::Invariant("function results"));
        }
        Ok(FrameResult::Returned(stack))
    }
    fn floating_error(error: FloatingError, function: u32, offset: usize) -> Error {
        match error {
            FloatingError::Trap(kind) => Error::Trap {
                kind,
                function,
                offset,
            },
            FloatingError::InvalidOperand => Error::Invariant("floating operand"),
        }
    }
}

/*!
安全入口只发布已校验的自有产物；每次调用独占槽位，运行结果与资源退出分别命名。
*/
#![forbid(unsafe_code)]

use crate::{
    compiler::lowering, platform::Memory, types::Context, CompiledFunction, Exit, NativeError,
    Program, Status,
};

impl CompiledFunction {
    pub fn mapping_granularity() -> Result<usize, NativeError> {
        Memory::mapping_granularity()
    }
    pub fn compile(program: &Program, budget_bytes: usize) -> Result<Self, NativeError> {
        let image = lowering::compile(program, budget_bytes)?;
        let code_bytes = image
            .words
            .len()
            .checked_mul(4)
            .ok_or(NativeError::Budget)?;
        let memory = Memory::publish(image)?;
        Ok(Self {
            memory,
            parameters: program.parameters,
            locals: program.locals,
            slots: program.slots,
            results: program.results,
            code_bytes,
        })
    }
    pub fn code_bytes(&self) -> usize {
        self.code_bytes
    }
    pub fn mapped_bytes(&self) -> usize {
        self.memory.mapped_bytes()
    }
    pub fn invoke(
        &self,
        arguments: &[i32],
        fuel: u64,
        max_stack: usize,
    ) -> Result<Exit, NativeError> {
        if arguments.len() != self.parameters {
            return Err(NativeError::Arguments);
        }
        let mut slots = vec![0; self.slots];
        slots
            .get_mut(..arguments.len())
            .ok_or(NativeError::Program("arguments"))?
            .copy_from_slice(arguments);
        let mut context = Context {
            slots: slots.as_mut_ptr(),
            fuel,
            max_stack: u64::try_from(max_stack).map_err(|_| NativeError::Program("stack limit"))?,
            status: 0,
            offset: 0,
        };
        self.memory.invoke(&mut context)?;
        let status = match context.status {
            0 => Status::Returned,
            1 => Status::Fuel,
            2 => Status::OperandLimit,
            3 => Status::LabelLimit,
            4 => Status::Unreachable,
            5 => Status::DivisionByZero,
            6 => Status::IntegerOverflow,
            _ => return Err(NativeError::Program("native exit status")),
        };
        let results = if status == Status::Returned {
            slots
                .get(self.locals..self.locals + self.results)
                .ok_or(NativeError::Program("results"))?
                .to_vec()
        } else {
            Vec::new()
        };
        Ok(Exit {
            status,
            offset: usize::try_from(context.offset)
                .map_err(|_| NativeError::Program("native offset"))?,
            remaining_fuel: context.fuel,
            results,
        })
    }
    pub fn close(self) -> Result<(), NativeError> {
        self.memory.close()
    }
}

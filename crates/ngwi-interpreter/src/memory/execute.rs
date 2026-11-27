/*!
内存指令经实例映射访问 Store 共享池；完整检查字节范围后才写入，失败附真实指令位置。
*/
use crate::{
    memory_bulk::bulk, memory_error::MemoryAccessError, memory_types::LinearMemory,
    simd_memory::memory as vector_memory, simd_types::SimdMemoryOp, store_types::Execution,
    types::Instruction, InterpreterError as Error, Trap, Value,
};
impl Execution<'_, '_> {
    pub(crate) fn value_address(value: Value, is64: bool) -> Result<u64, Error> {
        match (value, is64) {
            (Value::I32(v), false) => Ok(u64::from(u32::from_le_bytes(v.to_le_bytes()))),
            (Value::I64(v), true) => Ok(u64::from_le_bytes(v.to_le_bytes())),
            _ => Err(Error::Invariant("address type")),
        }
    }
    pub(crate) fn address(stack: &mut Vec<Value>, is64: bool) -> Result<u64, Error> {
        Self::value_address(Self::pop(stack)?, is64)
    }
    pub(crate) fn address_value(value: u64, is64: bool) -> Result<Value, Error> {
        if is64 {
            Ok(Value::I64(i64::from_le_bytes(value.to_le_bytes())))
        } else {
            Ok(Value::I32(i32::from_le_bytes(
                u32::try_from(value)
                    .map_err(|_| Error::Invariant("memory32 result"))?
                    .to_le_bytes(),
            )))
        }
    }
    pub(crate) fn memory_instruction(
        &mut self,
        operation: Instruction,
        stack: &mut Vec<Value>,
        function: u32,
        offset: usize,
    ) -> Result<(), Error> {
        let trap = |kind| Error::Trap {
            kind,
            function,
            offset,
        };
        match operation {
            Instruction::Load(kind, arg) => {
                let index = self.memory_index(arg.memory)?;
                let memory = self
                    .store
                    .memories
                    .get(index)
                    .ok_or(Error::Invariant("load memory"))?;
                let address = Self::address(stack, memory.ty.is64)?;
                stack.push(memory.load(kind, address, arg.offset).map_err(trap)?);
            }
            Instruction::Store(kind, arg) => {
                let value = Self::pop(stack)?;
                let index = self.memory_index(arg.memory)?;
                let memory = self
                    .store
                    .memories
                    .get_mut(index)
                    .ok_or(Error::Invariant("store memory"))?;
                let address = Self::address(stack, memory.ty.is64)?;
                memory
                    .store(kind, address, arg.offset, value)
                    .map_err(|error| match error {
                        MemoryAccessError::OutOfBounds => trap(Trap::MemoryOutOfBounds),
                        MemoryAccessError::TypeMismatch => Error::Invariant("store value type"),
                    })?;
            }
            Instruction::MemorySize(local) => {
                let index = self.memory_index(local)?;
                let memory = self
                    .store
                    .memories
                    .get(index)
                    .ok_or(Error::Invariant("size memory"))?;
                stack.push(Self::address_value(memory.size(), memory.ty.is64)?);
            }
            Instruction::MemoryGrow(local) => {
                let index = self.memory_index(local)?;
                let mut other_bytes = 0_usize;
                for (position, memory) in self.store.memories.iter().enumerate() {
                    if position != index {
                        other_bytes = other_bytes
                            .checked_add(memory.bytes.len())
                            .ok_or(Error::Resource("memory bytes"))?;
                    }
                }
                let budget = self
                    .store
                    .resources
                    .max_memory_bytes
                    .checked_sub(other_bytes)
                    .ok_or(Error::Invariant("memory budget"))?;
                let memory = self
                    .store
                    .memories
                    .get_mut(index)
                    .ok_or(Error::Invariant("grow memory"))?;
                let delta = Self::address(stack, memory.ty.is64)?;
                let result = memory.grow(delta, budget);
                stack.push(match result {
                    Some(old) => Self::address_value(old, memory.ty.is64)?,
                    None if memory.ty.is64 => Value::I64(-1),
                    None => Value::I32(-1),
                });
            }
            Instruction::MemoryFill(local) => {
                let index = self.memory_index(local)?;
                let memory = self
                    .store
                    .memories
                    .get_mut(index)
                    .ok_or(Error::Invariant("fill memory"))?;
                let length = Self::address(stack, memory.ty.is64)?;
                let value = Self::i32(stack)?.to_le_bytes()[0];
                let destination = Self::address(stack, memory.ty.is64)?;
                memory.fill(destination, value, length).map_err(trap)?;
            }
            Instruction::MemoryCopy {
                destination,
                source,
            } => {
                let destination = self.memory_index(destination)?;
                let source = self.memory_index(source)?;
                let destination64 = self
                    .store
                    .memories
                    .get(destination)
                    .ok_or(Error::Invariant("copy destination memory"))?
                    .ty
                    .is64;
                let source64 = self
                    .store
                    .memories
                    .get(source)
                    .ok_or(Error::Invariant("copy source memory"))?
                    .ty
                    .is64;
                let length = Self::address(stack, destination64 && source64)?;
                let source_address = Self::address(stack, source64)?;
                let destination_address = Self::address(stack, destination64)?;
                bulk::copy(
                    &mut self.store.memories,
                    destination,
                    source,
                    destination_address,
                    source_address,
                    length,
                )
                .map_err(trap)?;
            }
            Instruction::MemoryInit { memory, data } => {
                let length = u32::from_le_bytes(Self::i32(stack)?.to_le_bytes());
                let source = u32::from_le_bytes(Self::i32(stack)?.to_le_bytes());
                let data = self
                    .record()?
                    .data
                    .get(Self::local(data)?)
                    .ok_or(Error::Invariant("data segment"))?
                    .unwrap_or(&[]);
                let index = self.memory_index(memory)?;
                let memory = self
                    .store
                    .memories
                    .get_mut(index)
                    .ok_or(Error::Invariant("init memory"))?;
                let destination = Self::address(stack, memory.ty.is64)?;
                memory
                    .init(destination, source, length, data)
                    .map_err(trap)?;
            }
            Instruction::DataDrop(data) => {
                let index = Self::local(data)?;
                *self
                    .record_mut()?
                    .data
                    .get_mut(index)
                    .ok_or(Error::Invariant("drop data"))? = None;
            }
            Instruction::SimdMemory {
                operation,
                argument,
            } => {
                let needs_vector = matches!(
                    operation,
                    SimdMemoryOp::Store
                        | SimdMemoryOp::StoreLane { .. }
                        | SimdMemoryOp::LoadLane { .. }
                );
                let vector = if needs_vector {
                    let Value::V128(vector) = Self::pop(stack)? else {
                        return Err(Error::Invariant("SIMD memory vector"));
                    };
                    Some(vector)
                } else {
                    None
                };
                let index = self.memory_index(argument.memory)?;
                let memory = self
                    .store
                    .memories
                    .get_mut(index)
                    .ok_or(Error::Invariant("SIMD memory"))?;
                let address = Self::address(stack, memory.ty.is64)?;
                let width = vector_memory::access_bytes(operation)
                    .map_err(|_| Error::Invariant("SIMD memory width"))?;
                let width =
                    u64::try_from(width).map_err(|_| Error::Invariant("SIMD memory width"))?;
                let range =
                    LinearMemory::range(memory.bytes.len(), address, argument.offset, width)
                        .map_err(trap)?;
                if matches!(
                    operation,
                    SimdMemoryOp::Store | SimdMemoryOp::StoreLane { .. }
                ) {
                    let vector = vector.ok_or(Error::Invariant("SIMD store vector"))?;
                    let bytes = vector_memory::store(operation, vector)
                        .map_err(|_| Error::Invariant("SIMD store lane"))?;
                    memory
                        .bytes
                        .get_mut(range)
                        .ok_or_else(|| trap(Trap::MemoryOutOfBounds))?
                        .copy_from_slice(&bytes);
                } else {
                    let source = memory
                        .bytes
                        .get(range)
                        .ok_or_else(|| trap(Trap::MemoryOutOfBounds))?;
                    let result = vector_memory::load(operation, source, vector)
                        .map_err(|_| Error::Invariant("SIMD load lane"))?;
                    stack.push(Value::V128(result));
                }
            }
            _ => return Err(Error::Invariant("memory instruction")),
        }
        Ok(())
    }
}

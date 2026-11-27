/*!
线性内存采用规范固定的六十四 KiB 页；所有有效地址和长度先完整检查，再发生写入。
*/
use crate::error::{InterpreterError, Trap};
use crate::memory_error::MemoryAccessError;
use crate::memory_types::{LinearMemory, MemoryLoad, MemoryStore, MemoryType};
use crate::types::Value;
use std::ops::Range;

impl LinearMemory {
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    pub fn new(ty: MemoryType, max_bytes: usize) -> Result<Self, InterpreterError> {
        let bound = if ty.is64 { 1_u64 << 48 } else { 65536 };
        if ty.minimum > bound
            || ty
                .maximum
                .is_some_and(|maximum| maximum < ty.minimum || maximum > bound)
        {
            return Err(InterpreterError::Invariant("invalid memory limits"));
        }
        let length = ty
            .minimum
            .checked_mul(65536)
            .and_then(|length| usize::try_from(length).ok())
            .filter(|length| *length <= max_bytes)
            .ok_or(InterpreterError::Resource("memory bytes"))?;
        let mut bytes = Vec::new();
        bytes
            .try_reserve_exact(length)
            .map_err(|_| InterpreterError::Resource("memory bytes"))?;
        bytes.resize(length, 0);
        Ok(Self {
            ty,
            bytes,
            pages: ty.minimum,
        })
    }

    pub fn size(&self) -> u64 {
        self.pages
    }

    pub fn grow(&mut self, delta: u64, max_bytes: usize) -> Option<u64> {
        let old = self.size();
        let pages = old.checked_add(delta)?;
        let bound = if self.ty.is64 { 1_u64 << 48 } else { 65536 };
        if pages > self.ty.maximum.unwrap_or(bound) || pages > bound {
            return None;
        }
        let length = usize::try_from(pages.checked_mul(65536)?).ok()?;
        if length > max_bytes {
            return None;
        }
        let additional = length.checked_sub(self.bytes.len())?;
        self.bytes.try_reserve_exact(additional).ok()?;
        self.bytes.resize(length, 0);
        self.pages = pages;
        Some(old)
    }

    pub(crate) fn range(
        length: usize,
        address: u64,
        offset: u64,
        count: u64,
    ) -> Result<Range<usize>, Trap> {
        let start = address.checked_add(offset).ok_or(Trap::MemoryOutOfBounds)?;
        let end = start.checked_add(count).ok_or(Trap::MemoryOutOfBounds)?;
        let start = usize::try_from(start).map_err(|_| Trap::MemoryOutOfBounds)?;
        let end = usize::try_from(end).map_err(|_| Trap::MemoryOutOfBounds)?;
        if end > length {
            return Err(Trap::MemoryOutOfBounds);
        }
        Ok(start..end)
    }

    fn read<const N: usize>(&self, address: u64, offset: u64) -> Result<[u8; N], Trap> {
        let count = u64::try_from(N).map_err(|_| Trap::MemoryOutOfBounds)?;
        let range = Self::range(self.bytes.len(), address, offset, count)?;
        self.bytes
            .get(range)
            .ok_or(Trap::MemoryOutOfBounds)?
            .try_into()
            .map_err(|_| Trap::MemoryOutOfBounds)
    }

    pub fn load(&self, kind: MemoryLoad, address: u64, offset: u64) -> Result<Value, Trap> {
        Ok(match kind {
            MemoryLoad::I32 => Value::I32(i32::from_le_bytes(self.read(address, offset)?)),
            MemoryLoad::I64 => Value::I64(i64::from_le_bytes(self.read(address, offset)?)),
            MemoryLoad::F32 => Value::F32(f32::from_le_bytes(self.read(address, offset)?)),
            MemoryLoad::F64 => Value::F64(f64::from_le_bytes(self.read(address, offset)?)),
            MemoryLoad::I32_8S => {
                Value::I32(i32::from(i8::from_le_bytes(self.read(address, offset)?)))
            }
            MemoryLoad::I32_8U => {
                Value::I32(i32::from(u8::from_le_bytes(self.read(address, offset)?)))
            }
            MemoryLoad::I32_16S => {
                Value::I32(i32::from(i16::from_le_bytes(self.read(address, offset)?)))
            }
            MemoryLoad::I32_16U => {
                Value::I32(i32::from(u16::from_le_bytes(self.read(address, offset)?)))
            }
            MemoryLoad::I64_8S => {
                Value::I64(i64::from(i8::from_le_bytes(self.read(address, offset)?)))
            }
            MemoryLoad::I64_8U => {
                Value::I64(i64::from(u8::from_le_bytes(self.read(address, offset)?)))
            }
            MemoryLoad::I64_16S => {
                Value::I64(i64::from(i16::from_le_bytes(self.read(address, offset)?)))
            }
            MemoryLoad::I64_16U => {
                Value::I64(i64::from(u16::from_le_bytes(self.read(address, offset)?)))
            }
            MemoryLoad::I64_32S => {
                Value::I64(i64::from(i32::from_le_bytes(self.read(address, offset)?)))
            }
            MemoryLoad::I64_32U => {
                Value::I64(i64::from(u32::from_le_bytes(self.read(address, offset)?)))
            }
        })
    }

    pub fn store(
        &mut self,
        kind: MemoryStore,
        address: u64,
        offset: u64,
        value: Value,
    ) -> Result<(), MemoryAccessError> {
        let (bytes, width) = match (kind, value) {
            (MemoryStore::I32 | MemoryStore::I32_8 | MemoryStore::I32_16, Value::I32(value)) => {
                let mut bytes = [0; 8];
                bytes[..4].copy_from_slice(&value.to_le_bytes());
                let width = match kind {
                    MemoryStore::I32_8 => 1,
                    MemoryStore::I32_16 => 2,
                    _ => 4,
                };
                (bytes, width)
            }
            (
                MemoryStore::I64 | MemoryStore::I64_8 | MemoryStore::I64_16 | MemoryStore::I64_32,
                Value::I64(value),
            ) => {
                let width = match kind {
                    MemoryStore::I64_8 => 1,
                    MemoryStore::I64_16 => 2,
                    MemoryStore::I64_32 => 4,
                    _ => 8,
                };
                (value.to_le_bytes(), width)
            }
            (MemoryStore::F32, Value::F32(value)) => {
                let mut bytes = [0; 8];
                bytes[..4].copy_from_slice(&value.to_le_bytes());
                (bytes, 4)
            }
            (MemoryStore::F64, Value::F64(value)) => (value.to_le_bytes(), 8),
            _ => return Err(MemoryAccessError::TypeMismatch),
        };
        let count = u64::try_from(width).map_err(|_| MemoryAccessError::OutOfBounds)?;
        let range = Self::range(self.bytes.len(), address, offset, count)
            .map_err(|_| MemoryAccessError::OutOfBounds)?;
        let destination = self
            .bytes
            .get_mut(range)
            .ok_or(MemoryAccessError::OutOfBounds)?;
        let source = bytes.get(..width).ok_or(MemoryAccessError::OutOfBounds)?;
        destination.copy_from_slice(source);
        Ok(())
    }

    pub fn fill(&mut self, destination: u64, value: u8, length: u64) -> Result<(), Trap> {
        let range = Self::range(self.bytes.len(), destination, 0, length)?;
        self.bytes
            .get_mut(range)
            .ok_or(Trap::MemoryOutOfBounds)?
            .fill(value);
        Ok(())
    }

    pub fn copy_within(&mut self, destination: u64, source: u64, length: u64) -> Result<(), Trap> {
        let source = Self::range(self.bytes.len(), source, 0, length)?;
        let destination = Self::range(self.bytes.len(), destination, 0, length)?;
        self.bytes.copy_within(source, destination.start);
        Ok(())
    }

    pub fn init(
        &mut self,
        destination: u64,
        source: u32,
        length: u32,
        data: &[u8],
    ) -> Result<(), Trap> {
        let source = Self::range(data.len(), u64::from(source), 0, u64::from(length))?;
        let destination = Self::range(self.bytes.len(), destination, 0, u64::from(length))?;
        let source = data.get(source).ok_or(Trap::MemoryOutOfBounds)?;
        self.bytes
            .get_mut(destination)
            .ok_or(Trap::MemoryOutOfBounds)?
            .copy_from_slice(source);
        Ok(())
    }
}

#[cfg(test)]
mod tests;

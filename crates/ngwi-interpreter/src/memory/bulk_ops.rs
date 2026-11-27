/*!
跨内存复制在可变借用建立前按索引拆分，所有范围检查完成后才修改目标。
*/
pub(crate) mod bulk {
    use crate::error::Trap;
    use crate::memory_types::LinearMemory;

    pub fn copy(
        memories: &mut [LinearMemory],
        destination_memory: usize,
        source_memory: usize,
        destination: u64,
        source: u64,
        length: u64,
    ) -> Result<(), Trap> {
        if destination_memory == source_memory {
            return memories
                .get_mut(destination_memory)
                .ok_or(Trap::MemoryOutOfBounds)?
                .copy_within(destination, source, length);
        }
        let (destination_memory, source_memory) = if destination_memory < source_memory {
            let (left, right) = memories
                .split_at_mut_checked(source_memory)
                .ok_or(Trap::MemoryOutOfBounds)?;
            (
                left.get_mut(destination_memory)
                    .ok_or(Trap::MemoryOutOfBounds)?,
                right.first().ok_or(Trap::MemoryOutOfBounds)?,
            )
        } else {
            let (left, right) = memories
                .split_at_mut_checked(destination_memory)
                .ok_or(Trap::MemoryOutOfBounds)?;
            (
                right.first_mut().ok_or(Trap::MemoryOutOfBounds)?,
                left.get(source_memory).ok_or(Trap::MemoryOutOfBounds)?,
            )
        };
        let source_range = LinearMemory::range(source_memory.bytes.len(), source, 0, length)?;
        let destination_range =
            LinearMemory::range(destination_memory.bytes.len(), destination, 0, length)?;
        let source = source_memory
            .bytes
            .get(source_range)
            .ok_or(Trap::MemoryOutOfBounds)?;
        destination_memory
            .bytes
            .get_mut(destination_range)
            .ok_or(Trap::MemoryOutOfBounds)?
            .copy_from_slice(source);
        Ok(())
    }
}

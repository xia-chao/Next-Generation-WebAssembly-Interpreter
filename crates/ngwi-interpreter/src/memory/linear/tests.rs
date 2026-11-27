/*!
独立内存边界验证覆盖大小端、符号扩展、重叠复制、增长失败和零长度操作。
*/
mod cases {

    use crate::error::Trap;
    use crate::memory_bulk::bulk;
    use crate::memory_error::MemoryAccessError;
    use crate::memory_types::{LinearMemory, MemoryLoad, MemoryStore, MemoryType};
    use crate::types::Value;

    fn make_memory(is64: bool) -> Result<LinearMemory, crate::InterpreterError> {
        LinearMemory::new(
            MemoryType {
                is64,
                minimum: 1,
                maximum: Some(2),
            },
            131072,
        )
    }

    #[test]
    fn scalar_load_store_preserve_bits_and_sign_extensions(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let mut memory = make_memory(false)?;
        memory
            .store(MemoryStore::I64, 3, 0, Value::I64(-128))
            .unwrap();
        assert_eq!(
            memory.load(MemoryLoad::I64, 3, 0).unwrap(),
            Value::I64(-128)
        );
        assert_eq!(
            memory.load(MemoryLoad::I32_8S, 3, 0).unwrap(),
            Value::I32(-128)
        );
        assert_eq!(
            memory.load(MemoryLoad::I32_8U, 3, 0).unwrap(),
            Value::I32(128)
        );
        assert_eq!(
            memory.load(MemoryLoad::I64_16S, 3, 0).unwrap(),
            Value::I64(-128)
        );
        assert_eq!(
            memory.load(MemoryLoad::I64_32U, 3, 0).unwrap(),
            Value::I64(4294967168)
        );
        memory
            .store(MemoryStore::F32, 17, 0, Value::F32(-0.0))
            .unwrap();
        assert_eq!(
            memory.load(MemoryLoad::I32, 17, 0).unwrap(),
            Value::I32(i32::MIN)
        );
        memory
            .store(MemoryStore::I64_8, 65535, 0, Value::I64(511))
            .unwrap();
        assert_eq!(
            memory.load(MemoryLoad::I32_8U, 65535, 0).unwrap(),
            Value::I32(255)
        );
        println!("memory_scalar: little_endian=true sign_extension=true last_byte=255 negative_zero_bits=2147483648");
        Ok(())
    }

    #[test]
    fn invalid_access_and_address_overflow_leave_memory_unchanged(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let mut memory = make_memory(true)?;
        assert_eq!(
            memory.load(MemoryLoad::I32, u64::MAX, 1),
            Err(Trap::MemoryOutOfBounds)
        );
        assert_eq!(
            memory.load(MemoryLoad::I64, 65530, 0),
            Err(Trap::MemoryOutOfBounds)
        );
        assert_eq!(
            memory.store(MemoryStore::I64, 65535, 0, Value::I64(9)),
            Err(MemoryAccessError::OutOfBounds)
        );
        assert_eq!(
            memory.store(MemoryStore::I32, 0, 0, Value::I64(9)),
            Err(MemoryAccessError::TypeMismatch)
        );
        assert!(memory.bytes.iter().all(|byte| *byte == 0));
        println!("memory_invalid_access: offset_overflow=trap range_overflow=trap writes=0");
        Ok(())
    }

    #[test]
    fn growth_respects_declared_and_host_limits_without_mutation_on_failure(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let mut memory = make_memory(true)?;
        memory.bytes[0] = 11;
        assert_eq!(memory.grow(1, 131072), Some(1));
        assert_eq!(memory.size(), 2);
        assert_eq!(memory.bytes[0], 11);
        assert_eq!(memory.bytes[65536], 0);
        assert_eq!(memory.grow(1, 196608), None);
        assert_eq!(memory.grow(u64::MAX, 131072), None);
        assert_eq!(memory.grow(0, 131072), Some(2));
        let mut limited = make_memory(false)?;
        assert_eq!(limited.grow(1, 65536), None);
        assert_eq!(limited.size(), 1);
        println!(
            "memory_growth: old_pages=1 new_pages=2 maximum_failure=true host_limit_failure=true"
        );
        Ok(())
    }

    #[test]
    fn bulk_operations_check_empty_ranges_and_overlap_before_writing(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let mut memory = make_memory(false)?;
        memory.init(0, 0, 6, &[1, 2, 3, 4, 5, 6]).unwrap();
        memory.copy_within(1, 0, 5).unwrap();
        assert_eq!(&memory.bytes[..6], &[1, 1, 2, 3, 4, 5]);
        memory.copy_within(0, 1, 5).unwrap();
        assert_eq!(&memory.bytes[..6], &[1, 2, 3, 4, 5, 5]);
        assert_eq!(memory.fill(65536, 99, 0), Ok(()));
        assert_eq!(memory.fill(65537, 99, 0), Err(Trap::MemoryOutOfBounds));
        assert_eq!(memory.init(0, 1, 0, &[]), Err(Trap::MemoryOutOfBounds));
        assert_eq!(memory.init(0, 0, 0, &[]), Ok(()));
        assert_eq!(
            memory.copy_within(0, 65536, 1),
            Err(Trap::MemoryOutOfBounds)
        );
        assert_eq!(&memory.bytes[..6], &[1, 2, 3, 4, 5, 5]);
        println!("memory_bulk: overlap=memmove zero_length_end=accepted zero_length_past_end=trap failed_write_mutation=false");
        Ok(())
    }

    #[test]
    fn cross_memory_copy_handles_both_index_orders_and_empty_ranges(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let mut memories = vec![make_memory(false)?, make_memory(true)?];
        memories[0].init(5, 0, 3, &[7, 8, 9]).unwrap();
        bulk::copy(&mut memories, 1, 0, 11, 5, 3).unwrap();
        bulk::copy(&mut memories, 0, 1, 21, 11, 3).unwrap();
        assert_eq!(&memories[0].bytes[21..24], &[7, 8, 9]);
        assert_eq!(
            bulk::copy(&mut memories, 1, 0, 0, 65537, 0),
            Err(Trap::MemoryOutOfBounds)
        );
        assert_eq!(bulk::copy(&mut memories, 1, 0, 65536, 65536, 0), Ok(()));
        assert_eq!(
            bulk::copy(&mut memories, 99, 0, 0, 0, 0),
            Err(Trap::MemoryOutOfBounds)
        );
        println!(
            "memory_copy: memories=2 index_orders=both invalid_source=trap valid_empty_end=true"
        );
        Ok(())
    }

    #[test]
    fn every_scalar_load_and_store_shape_has_a_runtime_witness(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let mut memory = make_memory(false)?;
        let loads = [
            (MemoryLoad::I32, Value::I32(-1)),
            (MemoryLoad::I64, Value::I64(-1)),
            (MemoryLoad::I32_8S, Value::I32(-1)),
            (MemoryLoad::I32_8U, Value::I32(255)),
            (MemoryLoad::I32_16S, Value::I32(-1)),
            (MemoryLoad::I32_16U, Value::I32(65535)),
            (MemoryLoad::I64_8S, Value::I64(-1)),
            (MemoryLoad::I64_8U, Value::I64(255)),
            (MemoryLoad::I64_16S, Value::I64(-1)),
            (MemoryLoad::I64_16U, Value::I64(65535)),
            (MemoryLoad::I64_32S, Value::I64(-1)),
            (MemoryLoad::I64_32U, Value::I64(4294967295)),
        ];
        memory.fill(0, 255, 8).unwrap();
        for (operation, expected) in loads {
            let actual = memory.load(operation, 0, 0).unwrap();
            assert_eq!(actual, expected);
            println!("memory_load: operation={operation:?} actual={actual:?}");
        }
        let stores = [
            (MemoryStore::I32, Value::I32(-1), 4),
            (MemoryStore::I64, Value::I64(-1), 8),
            (MemoryStore::I32_8, Value::I32(-1), 1),
            (MemoryStore::I32_16, Value::I32(-1), 2),
            (MemoryStore::I64_8, Value::I64(-1), 1),
            (MemoryStore::I64_16, Value::I64(-1), 2),
            (MemoryStore::I64_32, Value::I64(-1), 4),
        ];
        for (operation, value, width) in stores {
            memory.fill(0, 0, 9).unwrap();
            memory.store(operation, 0, 0, value).unwrap();
            assert!(memory.bytes[..width].iter().all(|byte| *byte == 255));
            assert_eq!(memory.bytes[width], 0);
            println!(
                "memory_store: operation={operation:?} width={width} bytes={:?}",
                &memory.bytes[..width]
            );
        }
        memory
            .store(MemoryStore::F32, 0, 0, Value::F32(-1.5))
            .unwrap();
        assert_eq!(
            memory.load(MemoryLoad::F32, 0, 0).unwrap(),
            Value::F32(-1.5)
        );
        memory
            .store(MemoryStore::F64, 0, 0, Value::F64(-1.5))
            .unwrap();
        assert_eq!(
            memory.load(MemoryLoad::F64, 0, 0).unwrap(),
            Value::F64(-1.5)
        );
        println!("memory_float: f32=-1.5 f64=-1.5");
        Ok(())
    }
}

/*!
对象执行记录验证压缩字段、共享身份、重叠复制、默认值约束和预算拒绝的失败原子性。
*/
mod cases {

    use crate::gc_error::GcError;
    use crate::gc_types::{GcField, GcHeap, GcStorage};
    use crate::reference_types::{ReferenceKind, ReferenceType, ReferenceValue};
    use crate::types::{Value, ValueType};

    #[test]
    fn packed_struct_fields_truncate_and_sign_extend() {
        let mut heap = GcHeap::new();
        let fields = [
            GcField {
                storage: GcStorage::I8,
                mutable: true,
            },
            GcField {
                storage: GcStorage::I16,
                mutable: true,
            },
        ];
        let object = heap
            .allocate_struct(7, &fields, &[Value::I32(255), Value::I32(65535)], 4, 10)
            .unwrap();
        assert_eq!(heap.object_type(object), Ok(7));
        assert_eq!(
            heap.struct_get(object, 0, GcStorage::I8, true),
            Ok(Value::I32(-1))
        );
        assert_eq!(
            heap.struct_get(object, 0, GcStorage::I8, false),
            Ok(Value::I32(255))
        );
        heap.struct_set(object, 1, fields[1], Value::I32(65536))
            .unwrap();
        assert_eq!(
            heap.struct_get(object, 1, GcStorage::I16, false),
            Ok(Value::I32(0))
        );
        assert_eq!(
            heap.struct_get(object, 9, GcStorage::I8, false),
            Err(GcError::OutOfBounds)
        );
        println!("gc_packed_struct: type=7 i8_signed=-1 i8_unsigned=255 i16_wrap=0");
    }

    #[test]
    fn arrays_copy_overlap_and_reject_partial_writes() {
        let mut heap = GcHeap::new();
        let field = GcField {
            storage: GcStorage::I16,
            mutable: true,
        };
        let first = heap
            .allocate_array_values(
                3,
                field,
                &[Value::I32(1), Value::I32(2), Value::I32(3), Value::I32(4)],
                4,
                12,
            )
            .unwrap();
        let second = heap
            .allocate_array(3, field, Value::I32(0), 4, 4, 12)
            .unwrap();
        heap.array_copy(first, first, (1, 0), 3, (field, field))
            .unwrap();
        assert_eq!(
            heap.array_get(first, 3, GcStorage::I16, false),
            Ok(Value::I32(3))
        );
        heap.array_copy(second, first, (0, 0), 4, (field, field))
            .unwrap();
        heap.array_copy(first, second, (0, 1), 3, (field, field))
            .unwrap();
        assert_eq!(
            heap.array_get(first, 1, GcStorage::I16, false),
            Ok(Value::I32(2))
        );
        assert_eq!(heap.array_fill(first, 4, 0, field, Value::I32(99)), Ok(()));
        assert_eq!(
            heap.array_fill(first, 5, 0, field, Value::I32(99)),
            Err(GcError::OutOfBounds)
        );
        assert_eq!(
            heap.array_init(first, 0, &[Value::I32(9), Value::I64(9)], field),
            Err(GcError::TypeMismatch)
        );
        assert_eq!(
            heap.array_get(first, 0, GcStorage::I16, false),
            Ok(Value::I32(1))
        );
        assert_eq!(
            heap.array_copy(first, second, (0, 4), 1, (field, field)),
            Err(GcError::OutOfBounds)
        );
        println!("gc_array: overlap=true cross_object_both_orders=true zero_past_end=error failed_init_unchanged=true");
    }

    #[test]
    fn default_values_i31_and_resources_remain_explicit() {
        let nullable = GcStorage::Value(ValueType::Ref(ReferenceType {
            nullable: true,
            kind: ReferenceKind::Struct,
        }));
        let nonnullable = GcStorage::Value(ValueType::Ref(ReferenceType {
            nullable: false,
            kind: ReferenceKind::Struct,
        }));
        assert_eq!(
            GcHeap::default_value(nullable),
            Ok(Value::Ref(ReferenceValue::Null(ReferenceKind::Struct)))
        );
        assert_eq!(
            GcHeap::default_value(nonnullable),
            Err(GcError::TypeMismatch)
        );
        let value = GcHeap::i31(-1);
        assert_eq!(GcHeap::i31_get(value, true), Ok(-1));
        assert_eq!(GcHeap::i31_get(value, false), Ok(2147483647));
        assert_eq!(
            GcHeap::i31_get(ReferenceValue::Null(ReferenceKind::I31), false),
            Err(GcError::NullReference)
        );
        let mut heap = GcHeap::new();
        let field = GcField {
            storage: GcStorage::I8,
            mutable: true,
        };
        let empty = heap
            .allocate_array(0, field, Value::I32(0), 0, 1, 0)
            .unwrap();
        assert_eq!(heap.array_len(empty), Ok(0));
        assert_eq!(
            heap.allocate_array(0, field, Value::I32(0), 0, 1, 0),
            Err(GcError::Resource)
        );
        assert_eq!(heap.array_len(empty), Ok(0));
        let mut limited = GcHeap::new();
        assert_eq!(
            limited.allocate_array(0, field, Value::I32(0), 4, 8, 3),
            Err(GcError::Resource)
        );
        assert_eq!(
            limited.allocate_array(0, field, Value::I32(0), 1, 8, 3),
            Ok(0)
        );
        println!("gc_default_i31: nullable_default=null nonnullable_default=error signed=-1 unsigned=2147483647 resources=bounded");
    }
}

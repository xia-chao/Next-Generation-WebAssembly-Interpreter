/*!
宿主函数测试直接记录真实调用结果、回调拒绝与严格契约检查的失败面。
*/
mod cases {

    use crate::host_error::HostError;
    use crate::host_types::HostFunctions;
    use crate::types::{Value, ValueType};

    fn add(arguments: &[Value]) -> Result<Vec<Value>, HostError> {
        match arguments {
            [Value::I32(left), Value::I32(right)] => {
                Ok(vec![Value::I32(left.wrapping_add(*right))])
            }
            _ => Err(HostError::WrongArguments),
        }
    }
    fn wrong_result(_: &[Value]) -> Result<Vec<Value>, HostError> {
        Ok(vec![Value::I64(7)])
    }
    fn reject(_: &[Value]) -> Result<Vec<Value>, HostError> {
        Err(HostError::Rejected("fixture rejection"))
    }

    #[test]
    fn host_registration_and_call_preserve_typed_contract() {
        let mut functions = HostFunctions::new();
        functions
            .define(
                "env",
                "add",
                vec![ValueType::I32, ValueType::I32],
                vec![ValueType::I32],
                add,
            )
            .unwrap();
        assert_eq!(
            functions.define("env", "add", vec![], vec![], reject),
            Err(HostError::DuplicateImport)
        );
        let add = functions.resolve("env", "add").unwrap();
        let result = HostFunctions::invoke(add, &[Value::I32(40), Value::I32(2)]).unwrap();
        assert_eq!(result, vec![Value::I32(42)]);
        assert!(functions.resolve("missing", "add").is_none());
        assert_eq!(
            HostFunctions::invoke(add, &[Value::I32(1)]),
            Err(HostError::WrongArguments)
        );
        assert_eq!(
            HostFunctions::invoke(add, &[Value::I64(1), Value::I32(1)]),
            Err(HostError::WrongArguments)
        );
        println!("host_call: module=env name=add result=42 duplicate=error wrong_arguments=error");
    }

    #[test]
    fn host_results_and_rejections_are_not_wasm_traps() {
        let mut functions = HostFunctions::new();
        functions
            .define("env", "bad", vec![], vec![ValueType::I32], wrong_result)
            .unwrap();
        functions
            .define("env", "reject", vec![], vec![], reject)
            .unwrap();
        assert_eq!(
            HostFunctions::invoke(functions.resolve("env", "bad").unwrap(), &[]),
            Err(HostError::WrongResults)
        );
        assert_eq!(
            HostFunctions::invoke(functions.resolve("env", "reject").unwrap(), &[]),
            Err(HostError::Rejected("fixture rejection"))
        );
        println!("host_failure: wrong_results=error rejection=fixture_rejection");
    }

    fn identity(arguments: &[Value]) -> Result<Vec<Value>, HostError> {
        Ok(arguments.to_vec())
    }

    #[test]
    fn host_reference_and_vector_contracts_preserve_identity_and_bits() {
        use crate::host_types::HostFunction;
        use crate::reference_types::{ReferenceKind, ReferenceType, ReferenceValue};
        let function = HostFunction {
            params: vec![
                ValueType::Ref(ReferenceType {
                    nullable: true,
                    kind: ReferenceKind::Function,
                }),
                ValueType::Ref(ReferenceType {
                    nullable: true,
                    kind: ReferenceKind::External,
                }),
                ValueType::V128,
            ],
            results: vec![
                ValueType::Ref(ReferenceType {
                    nullable: true,
                    kind: ReferenceKind::Function,
                }),
                ValueType::Ref(ReferenceType {
                    nullable: true,
                    kind: ReferenceKind::External,
                }),
                ValueType::V128,
            ],
            callback: identity,
        };
        let values = [
            Value::Ref(ReferenceValue::Function(
                crate::store_address::FuncAddress {
                    store: crate::store_address::StoreId(1),
                    index: 7,
                },
            )),
            Value::Ref(ReferenceValue::External(9)),
            Value::V128([255; 16]),
        ];
        let result = HostFunctions::invoke(&function, &values).unwrap();
        assert_eq!(result.as_slice(), &values);
        let nulls = [
            Value::Ref(ReferenceValue::Null(ReferenceKind::Function)),
            Value::Ref(ReferenceValue::Null(ReferenceKind::External)),
            Value::V128([0; 16]),
        ];
        assert_eq!(
            HostFunctions::invoke(&function, &nulls).unwrap().as_slice(),
            &nulls
        );
        let wrong = [
            Value::Ref(ReferenceValue::Null(ReferenceKind::External)),
            values[1],
            values[2],
        ];
        assert_eq!(
            HostFunctions::invoke(&function, &wrong).unwrap().as_slice(),
            &wrong
        );
        println!("host_reference_vector: function_identity=7 external_identity=9 vector_bytes=255 null_types=matched null_heap_origin=ignored");
    }
}

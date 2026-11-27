/*!
公开类型句柄与引用分别检验 Store 所属域，数字编号相同不能构成跨存储身份。
*/
mod cases {
    use crate::{
        HostError, HostFunction, InstanceLimits, InterpreterError as Error, Module,
        ReferenceKind as K, ReferenceValue as R, Store, TableType, Value, ValueType,
    };

    fn empty(_: &[Value]) -> Result<Vec<Value>, HostError> {
        Ok(Vec::new())
    }
    #[test]
    fn concrete_host_declarations_require_owned_type_handles(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let first = Module::load(&wat::parse_str("(module (type (struct (field i32))))")?)?;
        let second = Module::load(&wat::parse_str("(module (type (struct (field f64))))")?)?;
        let mut a = Store::new(InstanceLimits::default())?;
        let mut b = Store::new(InstanceLimits::default())?;
        let a_types = a.module_types(&first)?;
        let b_types = b.module_types(&second)?;
        let a_type = *a_types.first().ok_or("missing first type")?;
        let b_type = *b_types.first().ok_or("missing second type")?;
        let reference = a.reference_type(a_type, true)?;
        assert!(matches!(
            b.reference_type(a_type, true),
            Err(Error::ForeignStore)
        ));
        assert!(matches!(
            b.define_global(
                ValueType::Ref(reference),
                false,
                Value::Ref(R::Null(K::Any))
            ),
            Err(Error::InvalidAddress(_))
        ));
        assert!(matches!(
            b.define_typed_global(a_type, true, false, Value::Ref(R::Null(K::Any))),
            Err(Error::ForeignStore)
        ));
        let table = TableType {
            is64: false,
            minimum: 1,
            maximum: Some(2),
            element: reference,
        };
        assert!(matches!(
            b.define_table(table, R::Null(K::Any)),
            Err(Error::InvalidAddress(_))
        ));
        assert!(matches!(
            b.define_typed_table(table, a_type, R::Null(K::Any)),
            Err(Error::ForeignStore)
        ));
        let global = b.define_typed_global(b_type, true, false, Value::Ref(R::Null(K::Any)))?;
        assert_eq!(b.get_global(global)?, Value::Ref(R::Null(K::Any)));
        b.define_typed_table(table, b_type, R::Null(K::Any))?;
        println!(
            "store_type_boundary: foreign_type=rejected raw_concrete=rejected owned_type=accepted"
        );
        Ok(())
    }
    #[test]
    fn typed_host_and_runtime_addresses_check_store_identity(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let module = Module::load(&wat::parse_str("(module (type (func)))")?)?;
        let host = HostFunction {
            params: Vec::new(),
            results: Vec::new(),
            callback: empty,
        };
        let mut a = Store::new(InstanceLimits::default())?;
        let mut b = Store::new(InstanceLimits::default())?;
        let types = a.module_types(&module)?;
        let ty = *types.first().ok_or("missing function type")?;
        assert!(matches!(
            b.define_typed_host("x", "f", &host, ty),
            Err(Error::ForeignStore)
        ));
        let address = a.define_typed_host("x", "f", &host, ty)?;
        let limits = crate::Limits {
            fuel: 100,
            max_call_depth: 10,
            max_stack_values: 100,
        };
        assert!(matches!(
            b.invoke_address(address, &[], limits),
            Err(Error::ForeignStore)
        ));
        assert!(a.invoke_address(address, &[], limits)?.is_empty());
        println!("store_address_boundary: foreign_host_type=rejected foreign_function=rejected host_only_store=executed");
        Ok(())
    }
}

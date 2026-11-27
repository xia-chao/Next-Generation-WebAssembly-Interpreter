/*!
存储类型测试以跨模块完整递归组、字段差异及声明子类型验证身份边界。
*/
mod cases {
    use crate::{
        reference_types::{ReferenceKind, ReferenceType},
        type_registry_types::TypeRegistry,
        types::ValueType,
        Module,
    };
    fn load(text: &str) -> Result<Module, Box<dyn std::error::Error>> {
        Ok(Module::load(&wat::parse_str(text)?)?)
    }
    #[test]
    fn recursive_groups_reuse_structure_across_local_indices(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let a=load("(module (rec (type $s (struct (field (ref null $a)))) (type $a (array (mut (ref null $s))))))")?;
        let b=load("(module (type (func)) (rec (type $s (struct (field (ref null $a)))) (type $a (array (mut (ref null $s))))))")?;
        let mut registry = TypeRegistry::default();
        let first = registry.intern_module(&a)?;
        let second = registry.intern_module(&b)?;
        assert_eq!(first.as_slice(), &second[1..]);
        println!(
            "store_type_registry: recursive_equivalence=true members=2 shifted_module_indices=true"
        );
        Ok(())
    }
    #[test]
    fn packed_mutability_and_final_status_distinguish_groups(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let a = load("(module (type (struct (field (mut i8)))))")?;
        let b = load("(module (type (struct (field (mut i16)))))")?;
        let c = load("(module (type (struct (field i8))))")?;
        let d = load("(module (type (sub (struct (field (mut i8))))))")?;
        let mut registry = TypeRegistry::default();
        let first = registry.intern_module(&a)?;
        for other in [&b, &c, &d] {
            assert_ne!(first, registry.intern_module(other)?);
        }
        println!("store_type_registry: packed_mutability_final_distinct=true");
        Ok(())
    }
    #[test]
    fn declaration_subtypes_and_abstract_bottoms_remain_compatible(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let module = load(
            "(module (type $base (sub (struct))) (type $child (sub $base (struct (field i32)))))",
        )?;
        let mut registry = TypeRegistry::default();
        let map = registry.intern_module(&module)?;
        assert!(registry.heap_subtype(
            ReferenceKind::Concrete(map[1]),
            ReferenceKind::Concrete(map[0])
        ));
        assert!(!registry.heap_subtype(
            ReferenceKind::Concrete(map[0]),
            ReferenceKind::Concrete(map[1])
        ));
        assert!(registry.heap_subtype(ReferenceKind::None, ReferenceKind::Concrete(map[1])));
        assert!(registry.heap_subtype(ReferenceKind::Concrete(map[1]), ReferenceKind::Any));
        println!("store_type_registry: declared_subtype=true reverse=false bottom=true");
        Ok(())
    }
    #[test]
    fn host_signature_uses_same_canonical_function_identity(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let module = load("(module (type (func (param i32) (result i64))))")?;
        let mut registry = TypeRegistry::default();
        let map = registry.intern_module(&module)?;
        assert_eq!(
            registry.intern_host(&[ValueType::I32], &[ValueType::I64])?,
            map[0]
        );
        assert!(registry
            .intern_host(
                &[ValueType::Ref(ReferenceType {
                    nullable: true,
                    kind: ReferenceKind::Concrete(0)
                })],
                &[]
            )
            .is_err());
        assert_eq!(registry.signature(map[0])?.results, vec![ValueType::I64]);
        println!("store_type_registry: host_equivalence=true local_concrete_host=rejected");
        Ok(())
    }
    #[test]
    fn empty_recursion_groups_allocate_no_identity() -> Result<(), Box<dyn std::error::Error>> {
        let module = load("(module (rec) (type (func)) (rec))")?;
        let mut registry = TypeRegistry::default();
        let map = registry.intern_module(&module)?;
        assert_eq!(map.len(), 1);
        assert_eq!(registry.types.len(), 1);
        println!("store_type_registry: empty_recursion_groups=true allocated_members=1");
        Ok(())
    }
}

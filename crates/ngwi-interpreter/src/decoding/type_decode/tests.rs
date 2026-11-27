/*!
类型解码验证递归组成员索引、函数签名空位、压缩字段和非固定规范的拒绝面。
*/
mod cases {

    use crate::gc_types::{GcComposite, GcStorage};
    use crate::reference_types::{ReferenceKind, ReferenceType};
    use crate::type_decode::decoding;
    use crate::type_decode_types::TypeDefinitions;
    use crate::types::ValueType;

    fn decode(text: &str) -> Result<TypeDefinitions, Box<dyn std::error::Error>> {
        let bytes = wat::parse_str(text)?;
        wasmparser::Validator::new_with_features(
            wasmparser::WasmFeatures::WASM3.difference(wasmparser::WasmFeatures::THREADS),
        )
        .validate_all(&bytes)?;
        for payload in wasmparser::Parser::new(0).parse_all(&bytes) {
            if let wasmparser::Payload::TypeSection(reader) = payload? {
                return Ok(decoding::read(reader)?);
            }
        }
        Err("fixture type section not found".into())
    }

    #[test]
    fn recursive_members_preserve_the_module_type_index_space(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let definitions=decode("(module (rec (type $s (struct (field (ref null $a)))) (type $a (array (mut (ref null $s))))) (type $f (func (result i32))) (func (type $f) i32.const 42))")?;
        assert_eq!(definitions.types.len(), 3);
        assert_eq!(definitions.rec_groups.len(), 2);
        assert_eq!(definitions.rec_groups[0].base, 0);
        assert_eq!(definitions.rec_groups[0].final_flags, vec![true, true]);
        assert!(definitions.signatures[0].is_none());
        assert!(definitions.signatures[1].is_none());
        assert_eq!(
            definitions.signatures[2].as_ref().unwrap().results,
            vec![ValueType::I32]
        );
        let GcComposite::Struct(fields) = &definitions.types[0].composite else {
            panic!("expected struct type");
        };
        let GcStorage::Value(ty) = fields[0].storage else {
            panic!("expected reference field");
        };
        assert_eq!(
            ty,
            ValueType::Ref(ReferenceType {
                nullable: true,
                kind: ReferenceKind::Concrete(1)
            })
        );
        let GcComposite::Array(field) = &definitions.types[1].composite else {
            panic!("expected array type");
        };
        let GcStorage::Value(ty) = field.storage else {
            panic!("expected reference element");
        };
        assert_eq!(
            ty,
            ValueType::Ref(ReferenceType {
                nullable: true,
                kind: ReferenceKind::Concrete(0)
            })
        );
        println!("type_decode_rec: members=3 struct_ref_index=1 array_ref_index=0 function_signature_index=2");
        Ok(())
    }

    #[test]
    fn packed_fields_and_supertypes_remain_named() -> Result<(), Box<dyn std::error::Error>> {
        let definitions=decode("(module (type $base (sub (struct (field (mut i8))))) (type $child (sub final $base (struct (field (mut i8)) (field i16)))))")?;
        assert_eq!(definitions.types[1].supertype, Some(0));
        assert_eq!(definitions.rec_groups[0].final_flags, vec![false]);
        assert_eq!(definitions.rec_groups[1].final_flags, vec![true]);
        let GcComposite::Struct(fields) = &definitions.types[1].composite else {
            panic!("expected struct type");
        };
        assert!(matches!(fields[0].storage, GcStorage::I8));
        assert!(fields[0].mutable);
        assert!(matches!(fields[1].storage, GcStorage::I16));
        assert!(!fields[1].mutable);
        println!("type_decode_fields: parent=0 packed=i8,i16 mutable=true,false");
        Ok(())
    }

    #[test]
    fn final_types_reject_declared_subtypes_during_validation(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let bytes = wat::parse_str(
            "(module (type $sealed (sub final (struct))) (type $child (sub $sealed (struct))))",
        )
        .unwrap();
        let result = crate::Module::load(&bytes);
        assert!(matches!(
            result,
            Err(crate::InterpreterError::Validation(_))
        ));
        println!("type_decode_final: declared_subtype=validation_error");
        Ok(())
    }

    #[test]
    fn shared_types_and_unknown_recursive_context_are_rejected(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let shared = wasmparser::HeapType::Abstract {
            shared: true,
            ty: wasmparser::AbstractHeapType::Func,
        };
        assert!(decoding::heap_type(shared).is_err());
        let local = wasmparser::HeapType::Concrete(wasmparser::UnpackedIndex::RecGroup(0));
        assert!(decoding::heap_type(local).is_err());
        assert_eq!(
            decoding::heap_type(wasmparser::HeapType::Abstract {
                shared: false,
                ty: wasmparser::AbstractHeapType::NoExn
            })
            .unwrap(),
            ReferenceKind::NoException
        );
        println!("type_decode_rejection: shared=unsupported missing_rec_context=unsupported noexn=mapped");
        Ok(())
    }
    #[test]
    fn imports_preserve_declaration_order_without_polluting_definitions(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let bytes=wat::parse_str("(module (type $t (func (param i32))) (import \"p\" \"memory\" (memory 1 2)) (import \"p\" \"f\" (func (type $t))) (import \"p\" \"table\" (table 1 2 funcref)) (import \"p\" \"global\" (global (mut i32))) (import \"p\" \"tag\" (tag (type $t))))")?;
        let module = crate::Module::load(&bytes)?;
        assert_eq!(module.imports.len(), 5);
        assert!(matches!(
            module.imports[0].kind,
            crate::store_types::ImportKind::Memory(_)
        ));
        assert!(matches!(
            module.imports[1].kind,
            crate::store_types::ImportKind::Function { .. }
        ));
        assert!(matches!(
            module.imports[2].kind,
            crate::store_types::ImportKind::Table(_)
        ));
        assert!(matches!(
            module.imports[3].kind,
            crate::store_types::ImportKind::Global { .. }
        ));
        assert!(matches!(
            module.imports[4].kind,
            crate::store_types::ImportKind::Tag { .. }
        ));
        assert!(
            module.memories.is_empty()
                && module.tables.is_empty()
                && module.globals.is_empty()
                && module.tags.is_empty()
        );
        println!(
            "store_import_decode: order=memory,function,table,global,tag defined_arrays_empty=true"
        );
        Ok(())
    }
}

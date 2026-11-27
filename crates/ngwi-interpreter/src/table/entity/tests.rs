/*!
表执行记录覆盖引用类别、增长失败、重叠与跨表复制、空段和原子边界检查。
*/
mod cases {

    use crate::reference_types::{ReferenceKind, ReferenceType, ReferenceValue};
    use crate::table_error::TableAccessError;
    use crate::table_types::{Table, TableType};

    fn function_table(is64: bool) -> Result<Table, crate::InterpreterError> {
        Table::new(
            TableType {
                is64,
                minimum: 4,
                maximum: Some(8),
                element: ReferenceType {
                    nullable: true,
                    kind: ReferenceKind::Function,
                },
            },
            ReferenceValue::Null(ReferenceKind::Function),
            8,
        )
    }

    #[test]
    fn table_reference_access_growth_and_type_checks() -> Result<(), Box<dyn std::error::Error>> {
        let mut table = function_table(true)?;
        assert_eq!(
            table.get(0),
            Ok(ReferenceValue::Null(ReferenceKind::Function))
        );
        table
            .set(
                0,
                ReferenceValue::Function(crate::store_address::FuncAddress {
                    store: crate::store_address::StoreId(1),
                    index: 3,
                }),
            )
            .unwrap();
        assert_eq!(
            table.get(0),
            Ok(ReferenceValue::Function(
                crate::store_address::FuncAddress {
                    store: crate::store_address::StoreId(1),
                    index: 3
                }
            ))
        );
        assert_eq!(
            table.set(0, ReferenceValue::External(3)),
            Err(TableAccessError::TypeMismatch)
        );
        assert_eq!(table.get(u64::MAX), Err(TableAccessError::OutOfBounds));
        assert_eq!(
            table.grow(
                2,
                ReferenceValue::Function(crate::store_address::FuncAddress {
                    store: crate::store_address::StoreId(1),
                    index: 7
                }),
                8
            ),
            Ok(Some(4))
        );
        assert_eq!(table.size(), 6);
        assert_eq!(
            table.get(5),
            Ok(ReferenceValue::Function(
                crate::store_address::FuncAddress {
                    store: crate::store_address::StoreId(1),
                    index: 7
                }
            ))
        );
        assert_eq!(
            table.grow(
                3,
                ReferenceValue::Function(crate::store_address::FuncAddress {
                    store: crate::store_address::StoreId(1),
                    index: 9
                }),
                16
            ),
            Ok(None)
        );
        assert_eq!(
            table.grow(
                u64::MAX,
                ReferenceValue::Function(crate::store_address::FuncAddress {
                    store: crate::store_address::StoreId(1),
                    index: 9
                }),
                16
            ),
            Ok(None)
        );
        assert_eq!(
            table.grow(
                1,
                ReferenceValue::Function(crate::store_address::FuncAddress {
                    store: crate::store_address::StoreId(1),
                    index: 9
                }),
                6
            ),
            Ok(None)
        );
        assert_eq!(table.size(), 6);
        println!("table_access: null=true function=3 grown_pages=6 failed_growth_unchanged=true type_mismatch=error");
        Ok(())
    }

    #[test]
    fn table_bulk_checks_all_bounds_before_mutating() -> Result<(), Box<dyn std::error::Error>> {
        let mut tables = vec![function_table(false)?, function_table(true)?];
        tables[0]
            .init(
                0,
                0,
                4,
                &[
                    ReferenceValue::Function(crate::store_address::FuncAddress {
                        store: crate::store_address::StoreId(1),
                        index: 1,
                    }),
                    ReferenceValue::Function(crate::store_address::FuncAddress {
                        store: crate::store_address::StoreId(1),
                        index: 2,
                    }),
                    ReferenceValue::Function(crate::store_address::FuncAddress {
                        store: crate::store_address::StoreId(1),
                        index: 3,
                    }),
                    ReferenceValue::Function(crate::store_address::FuncAddress {
                        store: crate::store_address::StoreId(1),
                        index: 4,
                    }),
                ],
            )
            .unwrap();
        Table::copy(&mut tables, 0, 0, 1, 0, 3).unwrap();
        assert_eq!(
            tables[0].entries,
            vec![
                ReferenceValue::Function(crate::store_address::FuncAddress {
                    store: crate::store_address::StoreId(1),
                    index: 1
                }),
                ReferenceValue::Function(crate::store_address::FuncAddress {
                    store: crate::store_address::StoreId(1),
                    index: 1
                }),
                ReferenceValue::Function(crate::store_address::FuncAddress {
                    store: crate::store_address::StoreId(1),
                    index: 2
                }),
                ReferenceValue::Function(crate::store_address::FuncAddress {
                    store: crate::store_address::StoreId(1),
                    index: 3
                })
            ]
        );
        Table::copy(&mut tables, 1, 0, 0, 0, 4).unwrap();
        Table::copy(&mut tables, 0, 1, 0, 1, 3).unwrap();
        assert_eq!(
            tables[0].get(0),
            Ok(ReferenceValue::Function(
                crate::store_address::FuncAddress {
                    store: crate::store_address::StoreId(1),
                    index: 1
                }
            ))
        );
        assert_eq!(
            tables[0].get(1),
            Ok(ReferenceValue::Function(
                crate::store_address::FuncAddress {
                    store: crate::store_address::StoreId(1),
                    index: 2
                }
            ))
        );
        assert_eq!(
            tables[0].fill(
                4,
                ReferenceValue::Function(crate::store_address::FuncAddress {
                    store: crate::store_address::StoreId(1),
                    index: 7
                }),
                0
            ),
            Ok(())
        );
        assert_eq!(
            tables[0].fill(
                5,
                ReferenceValue::Function(crate::store_address::FuncAddress {
                    store: crate::store_address::StoreId(1),
                    index: 7
                }),
                0
            ),
            Err(TableAccessError::OutOfBounds)
        );
        assert_eq!(
            tables[0].init(0, 1, 0, &[]),
            Err(TableAccessError::OutOfBounds)
        );
        assert_eq!(tables[0].init(0, 0, 0, &[]), Ok(()));
        assert_eq!(
            Table::copy(&mut tables, 1, 0, 0, 5, 0),
            Err(TableAccessError::OutOfBounds)
        );
        assert_eq!(Table::copy(&mut tables, 1, 0, 4, 4, 0), Ok(()));
        assert_eq!(
            tables[0].init(
                0,
                0,
                2,
                &[
                    ReferenceValue::Function(crate::store_address::FuncAddress {
                        store: crate::store_address::StoreId(1),
                        index: 99
                    }),
                    ReferenceValue::External(7)
                ]
            ),
            Err(TableAccessError::TypeMismatch)
        );
        assert_eq!(
            tables[0].get(0),
            Ok(ReferenceValue::Function(
                crate::store_address::FuncAddress {
                    store: crate::store_address::StoreId(1),
                    index: 1
                }
            ))
        );
        println!("table_bulk: same_table_overlap=true cross_table_both_orders=true empty_past_end=trap type_failure_partial_write=false");
        Ok(())
    }

    #[test]
    fn external_references_preserve_identity() -> Result<(), Box<dyn std::error::Error>> {
        let mut table = Table::new(
            TableType {
                is64: false,
                minimum: 1,
                maximum: Some(3),
                element: ReferenceType {
                    nullable: true,
                    kind: ReferenceKind::External,
                },
            },
            ReferenceValue::Null(ReferenceKind::External),
            3,
        )
        .unwrap();
        table.set(0, ReferenceValue::External(u64::MAX)).unwrap();
        assert_eq!(table.get(0), Ok(ReferenceValue::External(u64::MAX)));
        assert_eq!(table.grow(1, ReferenceValue::External(42), 3), Ok(Some(1)));
        assert_eq!(table.get(1), Ok(ReferenceValue::External(42)));
        println!("table_external: identity=18446744073709551615 grown_identity=42");
        Ok(())
    }

    #[test]
    fn null_heap_origin_does_not_override_nullability() -> Result<(), Box<dyn std::error::Error>> {
        let mut nullable = Table::new(
            TableType {
                is64: false,
                minimum: 1,
                maximum: Some(1),
                element: ReferenceType {
                    nullable: true,
                    kind: ReferenceKind::Function,
                },
            },
            ReferenceValue::Null(ReferenceKind::Any),
            1,
        )
        .unwrap();
        nullable
            .set(0, ReferenceValue::Null(ReferenceKind::Array))
            .unwrap();
        let mut nonnullable = Table::new(
            TableType {
                is64: false,
                minimum: 1,
                maximum: Some(1),
                element: ReferenceType {
                    nullable: false,
                    kind: ReferenceKind::Function,
                },
            },
            ReferenceValue::Function(crate::store_address::FuncAddress {
                store: crate::store_address::StoreId(1),
                index: 0,
            }),
            1,
        )
        .unwrap();
        assert_eq!(
            nonnullable.set(0, ReferenceValue::Null(ReferenceKind::Function)),
            Err(TableAccessError::TypeMismatch)
        );
        assert_eq!(
            nonnullable.get(0),
            Ok(ReferenceValue::Function(
                crate::store_address::FuncAddress {
                    store: crate::store_address::StoreId(1),
                    index: 0
                }
            ))
        );
        println!("table_nullability: nullable_accepts_any_null_heap_origin=true nonnullable_null=rejected");
        Ok(())
    }
}

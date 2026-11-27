/*!
先验证完整目标规范，再转换为自有指令；暂未实现的有效能力显式拒绝，不静默忽略节。
*/
pub(crate) mod loading {
    use crate::{
        constant::constants,
        exception_types::{ExceptionCatch, ExceptionHandler, TagDefinition},
        floating_types::{FloatBinary, FloatUnary, NumericConversion},
        memory_types::{MemoryLoad, MemoryStore, MemoryType},
        reference_types::{ReferenceType, ReferenceValue},
        simd_types::{SimdImmediate, SimdInstruction, SimdMemoryOp, SimdOpcode},
        store_types::{ImportDefinition, ImportKind},
        table_types::TableType,
        types::{
            BranchTable, Control, ControlKind, DataMode, DataSegment, ElementMode, ElementSegment,
            Export, Function, GlobalDefinition, Instruction, IntegerBinary, IntegerConversion,
            IntegerUnary, LocatedInstruction, MemoryArgument, Signature, TableDefinition,
        },
        InterpreterError as Error, Module, Value, ValueType,
    };
    use std::collections::BTreeMap;
    use wasmparser::{
        BlockType, ExternalKind, Operator, Parser, Payload, ValType, Validator, WasmFeatures,
    };

    fn block_arity(
        ty: BlockType,
        signatures: &[Option<Signature>],
    ) -> Result<(usize, usize), Error> {
        match ty {
            BlockType::Empty => Ok((0, 0)),
            BlockType::Type(ty) => {
                value_type(ty)?;
                Ok((0, 1))
            }
            BlockType::FuncType(index) => {
                let index = usize::try_from(index).map_err(|_| Error::Resource("block type"))?;
                let signature = signatures
                    .get(index)
                    .and_then(Option::as_ref)
                    .ok_or(Error::Invariant("block signature"))?;
                Ok((signature.params.len(), signature.results.len()))
            }
        }
    }

    fn reference_type(ty: wasmparser::RefType) -> Result<ReferenceType, Error> {
        match value_type(ValType::Ref(ty))? {
            ValueType::Ref(reference) => Ok(reference),
            _ => Err(Error::Invariant("reference type conversion")),
        }
    }

    fn value_type(ty: ValType) -> Result<ValueType, Error> {
        crate::type_decode::decoding::value_type(ty)
    }
    pub fn load(bytes: &[u8]) -> Result<Module, Error> {
        if bytes.len() > 2 * 1024 * 1024 {
            return Err(Error::Resource("module bytes"));
        }
        /*
        原子线程扩展不属于固定 Core 正文，不能因依赖的预置集合包含它就扩大目标。
        */
        Validator::new_with_features(WasmFeatures::WASM3.difference(WasmFeatures::THREADS))
            .validate_all(bytes)?;

        let mut module = Module {
            imports: Vec::new(),
            rec_groups: Vec::new(),
            signatures: Vec::new(),
            gc_types: Vec::new(),
            tables: Vec::new(),
            elements: Vec::new(),
            functions: Vec::new(),
            exports: BTreeMap::new(),
            memories: Vec::new(),
            globals: Vec::new(),
            data: Vec::new(),
            start: None,
            tags: Vec::new(),
        };
        let mut declarations = Vec::new();
        for payload in Parser::new(0).parse_all(bytes) {
            match payload? {
                Payload::Version { .. }
                | Payload::CodeSectionStart { .. }
                | Payload::CustomSection(_)
                | Payload::DataCountSection { .. }
                | Payload::End(_) => {}
                Payload::TypeSection(types) => {
                    let definitions = crate::type_decode::decoding::read(types)?;
                    module.signatures = definitions.signatures;
                    module.gc_types = definitions.types;
                    module.rec_groups = definitions.rec_groups;
                }
                Payload::FunctionSection(functions) => {
                    for ty in functions {
                        declarations
                            .push(usize::try_from(ty?).map_err(|_| Error::Resource("type index"))?);
                    }
                }
                Payload::MemorySection(memories) => {
                    for memory in memories {
                        let memory = memory?;
                        if memory.shared || memory.page_size_log2.is_some() {
                            return Err(Error::Unsupported {
                                feature: "non-Core memory declaration",
                                offset: None,
                            });
                        }
                        module.memories.push(MemoryType {
                            is64: memory.memory64,
                            minimum: memory.initial,
                            maximum: memory.maximum,
                        });
                    }
                }
                Payload::ImportSection(imports) => {
                    for import in imports.into_imports() {
                        let import = import?;
                        let kind = match import.ty {
                            wasmparser::TypeRef::Func(index) => {
                                let signature = usize::try_from(index)
                                    .map_err(|_| Error::Resource("type index"))?;
                                ImportKind::Function { signature }
                            }
                            wasmparser::TypeRef::Memory(memory) => {
                                if memory.shared || memory.page_size_log2.is_some() {
                                    return Err(Error::Unsupported {
                                        feature: "non-Core memory import",
                                        offset: None,
                                    });
                                }
                                ImportKind::Memory(MemoryType {
                                    is64: memory.memory64,
                                    minimum: memory.initial,
                                    maximum: memory.maximum,
                                })
                            }
                            wasmparser::TypeRef::Table(table) => {
                                if table.shared {
                                    return Err(Error::Unsupported {
                                        feature: "shared table import",
                                        offset: None,
                                    });
                                }
                                ImportKind::Table(TableType {
                                    is64: table.table64,
                                    minimum: table.initial,
                                    maximum: table.maximum,
                                    element: reference_type(table.element_type)?,
                                })
                            }
                            wasmparser::TypeRef::Global(global) => {
                                if global.shared {
                                    return Err(Error::Unsupported {
                                        feature: "shared global import",
                                        offset: None,
                                    });
                                }
                                ImportKind::Global {
                                    ty: value_type(global.content_type)?,
                                    mutable: global.mutable,
                                }
                            }
                            wasmparser::TypeRef::Tag(tag) => ImportKind::Tag {
                                signature: usize::try_from(tag.func_type_idx)
                                    .map_err(|_| Error::Resource("tag type index"))?,
                            },
                            wasmparser::TypeRef::FuncExact(_) => {
                                return Err(Error::Unsupported {
                                    feature: "exact function import",
                                    offset: None,
                                })
                            }
                        };
                        module.imports.push(ImportDefinition {
                            module: import.module.to_owned(),
                            name: import.name.to_owned(),
                            kind,
                        });
                    }
                }
                Payload::TableSection(tables) => {
                    for table in tables {
                        let table = table?;
                        let ValueType::Ref(element) =
                            value_type(ValType::Ref(table.ty.element_type))?
                        else {
                            return Err(Error::Invariant("table reference type"));
                        };
                        let ty = TableType {
                            is64: table.ty.table64,
                            minimum: table.ty.initial,
                            maximum: table.ty.maximum,
                            element,
                        };
                        let initial = match table.init {
                            wasmparser::TableInit::RefNull => {
                                vec![crate::types::ConstantInstruction::Value(Value::Ref(
                                    ReferenceValue::Null(element.kind),
                                ))]
                            }
                            wasmparser::TableInit::Expr(expr) => constants::decode(expr)?,
                        };
                        module.tables.push(TableDefinition { ty, initial });
                    }
                }
                Payload::ElementSection(elements) => {
                    for segment in elements {
                        let segment = segment?;
                        let mode = match segment.kind {
                            wasmparser::ElementKind::Passive => ElementMode::Passive,
                            wasmparser::ElementKind::Declared => ElementMode::Declarative,
                            wasmparser::ElementKind::Active {
                                table_index,
                                offset_expr,
                            } => ElementMode::Active {
                                table: table_index.unwrap_or(0),
                                offset: constants::decode(offset_expr)?,
                            },
                        };
                        let values = match segment.items {
                            wasmparser::ElementItems::Functions(functions) => functions
                                .into_iter()
                                .map(|index| {
                                    Ok(vec![crate::types::ConstantInstruction::RefFunc(index?)])
                                })
                                .collect::<Result<_, Error>>()?,
                            wasmparser::ElementItems::Expressions(_, values) => values
                                .into_iter()
                                .map(|expr| constants::decode(expr?))
                                .collect::<Result<_, Error>>()?,
                        };
                        module.elements.push(ElementSegment { mode, values });
                    }
                }
                Payload::GlobalSection(globals) => {
                    for global in globals {
                        let global = global?;
                        module.globals.push(GlobalDefinition {
                            ty: value_type(global.ty.content_type)?,
                            mutable: global.ty.mutable,
                            initial: constants::decode(global.init_expr)?,
                        });
                    }
                }
                Payload::StartSection { func, .. } => module.start = Some(func),
                Payload::TagSection(tags) => {
                    for tag in tags {
                        let tag = tag?;
                        module.tags.push(TagDefinition {
                            signature: usize::try_from(tag.func_type_idx)
                                .map_err(|_| Error::Resource("tag type index"))?,
                        });
                    }
                }
                Payload::DataSection(data) => {
                    for segment in data {
                        let segment = segment?;
                        let mode = match segment.kind {
                            wasmparser::DataKind::Passive => DataMode::Passive,
                            wasmparser::DataKind::Active {
                                memory_index,
                                offset_expr,
                            } => DataMode::Active {
                                memory: memory_index,
                                offset: constants::decode(offset_expr)?,
                            },
                        };
                        module.data.push(DataSegment {
                            mode,
                            bytes: segment.data.to_vec(),
                        });
                    }
                }
                Payload::ExportSection(exports) => {
                    for export in exports {
                        let export = export?;
                        let value = match export.kind {
                            ExternalKind::Func => Export::Function(export.index),
                            ExternalKind::Memory => Export::Memory(export.index),
                            ExternalKind::Global => Export::Global(export.index),
                            ExternalKind::Table => Export::Table(export.index),
                            ExternalKind::Tag => Export::Tag(export.index),
                            _ => {
                                return Err(Error::Unsupported {
                                    feature: "export kind",
                                    offset: None,
                                })
                            }
                        };
                        module.exports.insert(export.name.to_owned(), value);
                    }
                }
                Payload::CodeSectionEntry(body) => {
                    let signature = *declarations
                        .get(module.functions.len())
                        .ok_or(Error::Invariant("function declaration"))?;
                    let mut locals = Vec::new();
                    for declaration in body.get_locals_reader()? {
                        let (count, ty) = declaration?;
                        let count =
                            usize::try_from(count).map_err(|_| Error::Resource("locals"))?;
                        let end = locals
                            .len()
                            .checked_add(count)
                            .filter(|end| *end <= 100_000)
                            .ok_or(Error::Resource("locals"))?;
                        locals.resize(end, value_type(ty)?);
                    }
                    let mut reader = body.get_operators_reader()?;
                    let mut code = Vec::with_capacity(reader.get_binary_reader().bytes_remaining());
                    let mut has_label_branch = false;
                    /*
                    字节数只是标签数的上界；专用表首次出现对应指令才预留，增长预算保持原值。
                    */
                    let initial_capacity = reader.get_binary_reader().bytes_remaining().min(64);
                    let mut controls: Vec<Control> = Vec::with_capacity(0);
                    let mut open: Vec<usize> = Vec::with_capacity(0);
                    let mut branch_tables = Vec::with_capacity(0);
                    let mut handlers = Vec::with_capacity(0);
                    while !reader.eof() {
                        let (op, raw_offset) = reader.read_with_offset()?;
                        let offset = usize::try_from(raw_offset)
                            .map_err(|_| Error::Resource("byte position"))?;
                        let operation = match op {
                            Operator::Block { blockty }
                            | Operator::Loop { blockty }
                            | Operator::If { blockty } => {
                                let kind = match op {
                                    Operator::Block { .. } => ControlKind::Block,
                                    Operator::Loop { .. } => ControlKind::Loop,
                                    _ => ControlKind::If,
                                };
                                let (parameters, results) =
                                    block_arity(blockty, &module.signatures)?;
                                if controls.is_empty() {
                                    controls.reserve_exact(initial_capacity);
                                    open.reserve_exact(initial_capacity);
                                }
                                let control = controls.len();
                                controls.push(Control {
                                    kind,
                                    parameters,
                                    results,
                                    body: code.len() + 1,
                                    end: 0,
                                    alternative: None,
                                });
                                open.push(control);
                                Instruction::Enter(control)
                            }
                            Operator::TryTable { try_table } => {
                                let (parameters, results) =
                                    block_arity(try_table.ty, &module.signatures)?;
                                if controls.is_empty() {
                                    controls.reserve_exact(initial_capacity);
                                    open.reserve_exact(initial_capacity);
                                }
                                let control = controls.len();
                                controls.push(Control {
                                    kind: ControlKind::Try,
                                    parameters,
                                    results,
                                    body: code.len() + 1,
                                    end: 0,
                                    alternative: None,
                                });
                                open.push(control);
                                let handler = handlers.len();
                                let catches = try_table
                                    .catches
                                    .into_iter()
                                    .map(|catch| match catch {
                                        wasmparser::Catch::One { tag, label } => ExceptionCatch {
                                            tag: Some(tag),
                                            with_reference: false,
                                            depth: label,
                                        },
                                        wasmparser::Catch::OneRef { tag, label } => {
                                            ExceptionCatch {
                                                tag: Some(tag),
                                                with_reference: true,
                                                depth: label,
                                            }
                                        }
                                        wasmparser::Catch::All { label } => ExceptionCatch {
                                            tag: None,
                                            with_reference: false,
                                            depth: label,
                                        },
                                        wasmparser::Catch::AllRef { label } => ExceptionCatch {
                                            tag: None,
                                            with_reference: true,
                                            depth: label,
                                        },
                                    })
                                    .collect();
                                if handlers.is_empty() {
                                    handlers.reserve_exact(initial_capacity);
                                }
                                handlers.push(ExceptionHandler { control, catches });
                                Instruction::TryEnter(handler)
                            }
                            Operator::Throw { tag_index } => Instruction::Throw(tag_index),
                            Operator::ThrowRef => Instruction::ThrowRef,
                            Operator::Else => {
                                let control = *open.last().ok_or(Error::Invariant("else label"))?;
                                controls
                                    .get_mut(control)
                                    .ok_or(Error::Invariant("else control"))?
                                    .alternative = Some(code.len() + 1);
                                Instruction::Else
                            }
                            Operator::Br { relative_depth } => {
                                has_label_branch = true;
                                Instruction::Br(relative_depth)
                            }
                            Operator::BrIf { relative_depth } => {
                                has_label_branch = true;
                                Instruction::BrIf(relative_depth)
                            }
                            Operator::BrOnNull { relative_depth } => {
                                has_label_branch = true;
                                Instruction::BrOnNull(relative_depth)
                            }
                            Operator::BrOnNonNull { relative_depth } => {
                                has_label_branch = true;
                                Instruction::BrOnNonNull(relative_depth)
                            }
                            Operator::BrOnCast {
                                relative_depth,
                                from_ref_type,
                                to_ref_type,
                            } => {
                                has_label_branch = true;
                                Instruction::BrOnCast {
                                    depth: relative_depth,
                                    source: reference_type(from_ref_type)?,
                                    target: reference_type(to_ref_type)?,
                                    fail: false,
                                }
                            }
                            Operator::BrOnCastFail {
                                relative_depth,
                                from_ref_type,
                                to_ref_type,
                            } => {
                                has_label_branch = true;
                                Instruction::BrOnCast {
                                    depth: relative_depth,
                                    source: reference_type(from_ref_type)?,
                                    target: reference_type(to_ref_type)?,
                                    fail: true,
                                }
                            }
                            Operator::BrTable { targets } => {
                                has_label_branch = true;
                                let table = branch_tables.len();
                                if branch_tables.is_empty() {
                                    branch_tables.reserve_exact(initial_capacity);
                                }
                                branch_tables.push(BranchTable {
                                    targets: targets.targets().collect::<Result<_, _>>()?,
                                    default: targets.default(),
                                });
                                Instruction::BrTable(table)
                            }
                            Operator::I32Const { value } => Instruction::Const(Value::I32(value)),
                            Operator::I64Const { value } => Instruction::Const(Value::I64(value)),
                            Operator::F32Const { value } => {
                                Instruction::Const(Value::F32(f32::from_bits(value.bits())))
                            }
                            Operator::F64Const { value } => {
                                Instruction::Const(Value::F64(f64::from_bits(value.bits())))
                            }
                            Operator::LocalGet { local_index } => {
                                Instruction::LocalGet(local_index)
                            }
                            Operator::LocalSet { local_index } => {
                                Instruction::LocalSet(local_index)
                            }
                            Operator::LocalTee { local_index } => {
                                Instruction::LocalTee(local_index)
                            }
                            Operator::Call { function_index } => Instruction::Call(function_index),
                            Operator::ReturnCall { function_index } => {
                                Instruction::TailCall(function_index)
                            }
                            Operator::CallRef { type_index } => Instruction::CallRef {
                                signature: usize::try_from(type_index)
                                    .map_err(|_| Error::Resource("reference call type"))?,
                                tail: false,
                            },
                            Operator::ReturnCallRef { type_index } => Instruction::CallRef {
                                signature: usize::try_from(type_index)
                                    .map_err(|_| Error::Resource("reference call type"))?,
                                tail: true,
                            },
                            Operator::RefAsNonNull => Instruction::RefAsNonNull,
                            Operator::Drop => Instruction::Drop,
                            Operator::Select => Instruction::Select,
                            Operator::TypedSelect { ty } => {
                                value_type(ty)?;
                                Instruction::Select
                            }
                            Operator::Return => Instruction::Return,
                            Operator::End => {
                                if let Some(control) = open.pop() {
                                    controls
                                        .get_mut(control)
                                        .ok_or(Error::Invariant("end control"))?
                                        .end = code.len();
                                }
                                Instruction::End
                            }
                            Operator::Unreachable => Instruction::Unreachable,
                            Operator::Nop => Instruction::Nop,
                            Operator::F32Abs => Instruction::FloatUnary(FloatUnary::Abs),
                            Operator::F32Neg => Instruction::FloatUnary(FloatUnary::Neg),
                            Operator::F32Ceil => Instruction::FloatUnary(FloatUnary::Ceil),
                            Operator::F32Floor => Instruction::FloatUnary(FloatUnary::Floor),
                            Operator::F32Trunc => Instruction::FloatUnary(FloatUnary::Trunc),
                            Operator::F32Nearest => Instruction::FloatUnary(FloatUnary::Nearest),
                            Operator::F32Sqrt => Instruction::FloatUnary(FloatUnary::Sqrt),
                            Operator::F32Add => Instruction::FloatBinary(FloatBinary::Add),
                            Operator::F32Sub => Instruction::FloatBinary(FloatBinary::Sub),
                            Operator::F32Mul => Instruction::FloatBinary(FloatBinary::Mul),
                            Operator::F32Div => Instruction::FloatBinary(FloatBinary::Div),
                            Operator::F32Min => Instruction::FloatBinary(FloatBinary::Min),
                            Operator::F32Max => Instruction::FloatBinary(FloatBinary::Max),
                            Operator::F32Copysign => {
                                Instruction::FloatBinary(FloatBinary::CopySign)
                            }
                            Operator::F32Eq => Instruction::FloatBinary(FloatBinary::Eq),
                            Operator::F32Ne => Instruction::FloatBinary(FloatBinary::Ne),
                            Operator::F32Lt => Instruction::FloatBinary(FloatBinary::Lt),
                            Operator::F32Gt => Instruction::FloatBinary(FloatBinary::Gt),
                            Operator::F32Le => Instruction::FloatBinary(FloatBinary::Le),
                            Operator::F32Ge => Instruction::FloatBinary(FloatBinary::Ge),
                            Operator::F64Abs => Instruction::FloatUnary(FloatUnary::Abs),
                            Operator::F64Neg => Instruction::FloatUnary(FloatUnary::Neg),
                            Operator::F64Ceil => Instruction::FloatUnary(FloatUnary::Ceil),
                            Operator::F64Floor => Instruction::FloatUnary(FloatUnary::Floor),
                            Operator::F64Trunc => Instruction::FloatUnary(FloatUnary::Trunc),
                            Operator::F64Nearest => Instruction::FloatUnary(FloatUnary::Nearest),
                            Operator::F64Sqrt => Instruction::FloatUnary(FloatUnary::Sqrt),
                            Operator::F64Add => Instruction::FloatBinary(FloatBinary::Add),
                            Operator::F64Sub => Instruction::FloatBinary(FloatBinary::Sub),
                            Operator::F64Mul => Instruction::FloatBinary(FloatBinary::Mul),
                            Operator::F64Div => Instruction::FloatBinary(FloatBinary::Div),
                            Operator::F64Min => Instruction::FloatBinary(FloatBinary::Min),
                            Operator::F64Max => Instruction::FloatBinary(FloatBinary::Max),
                            Operator::F64Copysign => {
                                Instruction::FloatBinary(FloatBinary::CopySign)
                            }
                            Operator::F64Eq => Instruction::FloatBinary(FloatBinary::Eq),
                            Operator::F64Ne => Instruction::FloatBinary(FloatBinary::Ne),
                            Operator::F64Lt => Instruction::FloatBinary(FloatBinary::Lt),
                            Operator::F64Gt => Instruction::FloatBinary(FloatBinary::Gt),
                            Operator::F64Le => Instruction::FloatBinary(FloatBinary::Le),
                            Operator::F64Ge => Instruction::FloatBinary(FloatBinary::Ge),
                            Operator::I32TruncF32S => {
                                Instruction::NumericConvert(NumericConversion::I32TruncF32S)
                            }
                            Operator::I32TruncF32U => {
                                Instruction::NumericConvert(NumericConversion::I32TruncF32U)
                            }
                            Operator::I32TruncF64S => {
                                Instruction::NumericConvert(NumericConversion::I32TruncF64S)
                            }
                            Operator::I32TruncF64U => {
                                Instruction::NumericConvert(NumericConversion::I32TruncF64U)
                            }
                            Operator::I64TruncF32S => {
                                Instruction::NumericConvert(NumericConversion::I64TruncF32S)
                            }
                            Operator::I64TruncF32U => {
                                Instruction::NumericConvert(NumericConversion::I64TruncF32U)
                            }
                            Operator::I64TruncF64S => {
                                Instruction::NumericConvert(NumericConversion::I64TruncF64S)
                            }
                            Operator::I64TruncF64U => {
                                Instruction::NumericConvert(NumericConversion::I64TruncF64U)
                            }
                            Operator::I32TruncSatF32S => {
                                Instruction::NumericConvert(NumericConversion::I32TruncSatF32S)
                            }
                            Operator::I32TruncSatF32U => {
                                Instruction::NumericConvert(NumericConversion::I32TruncSatF32U)
                            }
                            Operator::I32TruncSatF64S => {
                                Instruction::NumericConvert(NumericConversion::I32TruncSatF64S)
                            }
                            Operator::I32TruncSatF64U => {
                                Instruction::NumericConvert(NumericConversion::I32TruncSatF64U)
                            }
                            Operator::I64TruncSatF32S => {
                                Instruction::NumericConvert(NumericConversion::I64TruncSatF32S)
                            }
                            Operator::I64TruncSatF32U => {
                                Instruction::NumericConvert(NumericConversion::I64TruncSatF32U)
                            }
                            Operator::I64TruncSatF64S => {
                                Instruction::NumericConvert(NumericConversion::I64TruncSatF64S)
                            }
                            Operator::I64TruncSatF64U => {
                                Instruction::NumericConvert(NumericConversion::I64TruncSatF64U)
                            }
                            Operator::F32ConvertI32S => {
                                Instruction::NumericConvert(NumericConversion::F32ConvertI32S)
                            }
                            Operator::F32ConvertI32U => {
                                Instruction::NumericConvert(NumericConversion::F32ConvertI32U)
                            }
                            Operator::F32ConvertI64S => {
                                Instruction::NumericConvert(NumericConversion::F32ConvertI64S)
                            }
                            Operator::F32ConvertI64U => {
                                Instruction::NumericConvert(NumericConversion::F32ConvertI64U)
                            }
                            Operator::F64ConvertI32S => {
                                Instruction::NumericConvert(NumericConversion::F64ConvertI32S)
                            }
                            Operator::F64ConvertI32U => {
                                Instruction::NumericConvert(NumericConversion::F64ConvertI32U)
                            }
                            Operator::F64ConvertI64S => {
                                Instruction::NumericConvert(NumericConversion::F64ConvertI64S)
                            }
                            Operator::F64ConvertI64U => {
                                Instruction::NumericConvert(NumericConversion::F64ConvertI64U)
                            }
                            Operator::F32DemoteF64 => {
                                Instruction::NumericConvert(NumericConversion::F32DemoteF64)
                            }
                            Operator::F64PromoteF32 => {
                                Instruction::NumericConvert(NumericConversion::F64PromoteF32)
                            }
                            Operator::I32ReinterpretF32 => {
                                Instruction::NumericConvert(NumericConversion::I32ReinterpretF32)
                            }
                            Operator::I64ReinterpretF64 => {
                                Instruction::NumericConvert(NumericConversion::I64ReinterpretF64)
                            }
                            Operator::F32ReinterpretI32 => {
                                Instruction::NumericConvert(NumericConversion::F32ReinterpretI32)
                            }
                            Operator::F64ReinterpretI64 => {
                                Instruction::NumericConvert(NumericConversion::F64ReinterpretI64)
                            }
                            Operator::I32Load { memarg } => Instruction::Load(
                                MemoryLoad::I32,
                                MemoryArgument {
                                    memory: memarg.memory,
                                    offset: memarg.offset,
                                },
                            ),
                            Operator::I64Load { memarg } => Instruction::Load(
                                MemoryLoad::I64,
                                MemoryArgument {
                                    memory: memarg.memory,
                                    offset: memarg.offset,
                                },
                            ),
                            Operator::F32Load { memarg } => Instruction::Load(
                                MemoryLoad::F32,
                                MemoryArgument {
                                    memory: memarg.memory,
                                    offset: memarg.offset,
                                },
                            ),
                            Operator::F64Load { memarg } => Instruction::Load(
                                MemoryLoad::F64,
                                MemoryArgument {
                                    memory: memarg.memory,
                                    offset: memarg.offset,
                                },
                            ),
                            Operator::I32Load8S { memarg } => Instruction::Load(
                                MemoryLoad::I32_8S,
                                MemoryArgument {
                                    memory: memarg.memory,
                                    offset: memarg.offset,
                                },
                            ),
                            Operator::I32Load8U { memarg } => Instruction::Load(
                                MemoryLoad::I32_8U,
                                MemoryArgument {
                                    memory: memarg.memory,
                                    offset: memarg.offset,
                                },
                            ),
                            Operator::I32Load16S { memarg } => Instruction::Load(
                                MemoryLoad::I32_16S,
                                MemoryArgument {
                                    memory: memarg.memory,
                                    offset: memarg.offset,
                                },
                            ),
                            Operator::I32Load16U { memarg } => Instruction::Load(
                                MemoryLoad::I32_16U,
                                MemoryArgument {
                                    memory: memarg.memory,
                                    offset: memarg.offset,
                                },
                            ),
                            Operator::I64Load8S { memarg } => Instruction::Load(
                                MemoryLoad::I64_8S,
                                MemoryArgument {
                                    memory: memarg.memory,
                                    offset: memarg.offset,
                                },
                            ),
                            Operator::I64Load8U { memarg } => Instruction::Load(
                                MemoryLoad::I64_8U,
                                MemoryArgument {
                                    memory: memarg.memory,
                                    offset: memarg.offset,
                                },
                            ),
                            Operator::I64Load16S { memarg } => Instruction::Load(
                                MemoryLoad::I64_16S,
                                MemoryArgument {
                                    memory: memarg.memory,
                                    offset: memarg.offset,
                                },
                            ),
                            Operator::I64Load16U { memarg } => Instruction::Load(
                                MemoryLoad::I64_16U,
                                MemoryArgument {
                                    memory: memarg.memory,
                                    offset: memarg.offset,
                                },
                            ),
                            Operator::I64Load32S { memarg } => Instruction::Load(
                                MemoryLoad::I64_32S,
                                MemoryArgument {
                                    memory: memarg.memory,
                                    offset: memarg.offset,
                                },
                            ),
                            Operator::I64Load32U { memarg } => Instruction::Load(
                                MemoryLoad::I64_32U,
                                MemoryArgument {
                                    memory: memarg.memory,
                                    offset: memarg.offset,
                                },
                            ),
                            Operator::I32Store { memarg } => Instruction::Store(
                                MemoryStore::I32,
                                MemoryArgument {
                                    memory: memarg.memory,
                                    offset: memarg.offset,
                                },
                            ),
                            Operator::I64Store { memarg } => Instruction::Store(
                                MemoryStore::I64,
                                MemoryArgument {
                                    memory: memarg.memory,
                                    offset: memarg.offset,
                                },
                            ),
                            Operator::F32Store { memarg } => Instruction::Store(
                                MemoryStore::F32,
                                MemoryArgument {
                                    memory: memarg.memory,
                                    offset: memarg.offset,
                                },
                            ),
                            Operator::F64Store { memarg } => Instruction::Store(
                                MemoryStore::F64,
                                MemoryArgument {
                                    memory: memarg.memory,
                                    offset: memarg.offset,
                                },
                            ),
                            Operator::I32Store8 { memarg } => Instruction::Store(
                                MemoryStore::I32_8,
                                MemoryArgument {
                                    memory: memarg.memory,
                                    offset: memarg.offset,
                                },
                            ),
                            Operator::I32Store16 { memarg } => Instruction::Store(
                                MemoryStore::I32_16,
                                MemoryArgument {
                                    memory: memarg.memory,
                                    offset: memarg.offset,
                                },
                            ),
                            Operator::I64Store8 { memarg } => Instruction::Store(
                                MemoryStore::I64_8,
                                MemoryArgument {
                                    memory: memarg.memory,
                                    offset: memarg.offset,
                                },
                            ),
                            Operator::I64Store16 { memarg } => Instruction::Store(
                                MemoryStore::I64_16,
                                MemoryArgument {
                                    memory: memarg.memory,
                                    offset: memarg.offset,
                                },
                            ),
                            Operator::I64Store32 { memarg } => Instruction::Store(
                                MemoryStore::I64_32,
                                MemoryArgument {
                                    memory: memarg.memory,
                                    offset: memarg.offset,
                                },
                            ),
                            Operator::GlobalGet { global_index } => {
                                Instruction::GlobalGet(global_index)
                            }
                            Operator::TableGet { table } => Instruction::TableGet(table),
                            Operator::TableSet { table } => Instruction::TableSet(table),
                            Operator::TableSize { table } => Instruction::TableSize(table),
                            Operator::TableGrow { table } => Instruction::TableGrow(table),
                            Operator::TableFill { table } => Instruction::TableFill(table),
                            Operator::TableCopy {
                                dst_table,
                                src_table,
                            } => Instruction::TableCopy {
                                destination: dst_table,
                                source: src_table,
                            },
                            Operator::TableInit { elem_index, table } => Instruction::TableInit {
                                table,
                                element: elem_index,
                            },
                            Operator::ElemDrop { elem_index } => {
                                Instruction::ElementDrop(elem_index)
                            }
                            Operator::RefNull { hty } => {
                                Instruction::RefNull(crate::type_decode::decoding::heap_type(hty)?)
                            }
                            Operator::RefFunc { function_index } => {
                                Instruction::RefFunc(function_index)
                            }
                            Operator::RefIsNull => Instruction::RefIsNull,
                            Operator::CallIndirect {
                                type_index,
                                table_index,
                            } => Instruction::CallIndirect {
                                table: table_index,
                                signature: usize::try_from(type_index)
                                    .map_err(|_| Error::Resource("type index"))?,
                                tail: false,
                            },
                            Operator::ReturnCallIndirect {
                                type_index,
                                table_index,
                            } => Instruction::CallIndirect {
                                table: table_index,
                                signature: usize::try_from(type_index)
                                    .map_err(|_| Error::Resource("type index"))?,
                                tail: true,
                            },
                            Operator::GlobalSet { global_index } => {
                                Instruction::GlobalSet(global_index)
                            }
                            Operator::MemorySize { mem } => Instruction::MemorySize(mem),
                            Operator::MemoryGrow { mem } => Instruction::MemoryGrow(mem),
                            Operator::MemoryFill { mem } => Instruction::MemoryFill(mem),
                            Operator::MemoryCopy { dst_mem, src_mem } => Instruction::MemoryCopy {
                                destination: dst_mem,
                                source: src_mem,
                            },
                            Operator::MemoryInit { data_index, mem } => Instruction::MemoryInit {
                                memory: mem,
                                data: data_index,
                            },
                            Operator::DataDrop { data_index } => Instruction::DataDrop(data_index),
                            Operator::V128Const { value } => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::V128Const,
                                immediate: SimdImmediate::Const(*value.bytes()),
                            }),
                            Operator::I8x16Shuffle { lanes } => {
                                Instruction::Simd(SimdInstruction {
                                    opcode: SimdOpcode::I8x16Shuffle,
                                    immediate: SimdImmediate::Shuffle(lanes),
                                })
                            }
                            Operator::I8x16ExtractLaneS { lane } => {
                                Instruction::Simd(SimdInstruction {
                                    opcode: SimdOpcode::I8x16ExtractLaneS,
                                    immediate: SimdImmediate::Lane(lane),
                                })
                            }
                            Operator::I8x16ExtractLaneU { lane } => {
                                Instruction::Simd(SimdInstruction {
                                    opcode: SimdOpcode::I8x16ExtractLaneU,
                                    immediate: SimdImmediate::Lane(lane),
                                })
                            }
                            Operator::I8x16ReplaceLane { lane } => {
                                Instruction::Simd(SimdInstruction {
                                    opcode: SimdOpcode::I8x16ReplaceLane,
                                    immediate: SimdImmediate::Lane(lane),
                                })
                            }
                            Operator::I16x8ExtractLaneS { lane } => {
                                Instruction::Simd(SimdInstruction {
                                    opcode: SimdOpcode::I16x8ExtractLaneS,
                                    immediate: SimdImmediate::Lane(lane),
                                })
                            }
                            Operator::I16x8ExtractLaneU { lane } => {
                                Instruction::Simd(SimdInstruction {
                                    opcode: SimdOpcode::I16x8ExtractLaneU,
                                    immediate: SimdImmediate::Lane(lane),
                                })
                            }
                            Operator::I16x8ReplaceLane { lane } => {
                                Instruction::Simd(SimdInstruction {
                                    opcode: SimdOpcode::I16x8ReplaceLane,
                                    immediate: SimdImmediate::Lane(lane),
                                })
                            }
                            Operator::I32x4ExtractLane { lane } => {
                                Instruction::Simd(SimdInstruction {
                                    opcode: SimdOpcode::I32x4ExtractLane,
                                    immediate: SimdImmediate::Lane(lane),
                                })
                            }
                            Operator::I32x4ReplaceLane { lane } => {
                                Instruction::Simd(SimdInstruction {
                                    opcode: SimdOpcode::I32x4ReplaceLane,
                                    immediate: SimdImmediate::Lane(lane),
                                })
                            }
                            Operator::I64x2ExtractLane { lane } => {
                                Instruction::Simd(SimdInstruction {
                                    opcode: SimdOpcode::I64x2ExtractLane,
                                    immediate: SimdImmediate::Lane(lane),
                                })
                            }
                            Operator::I64x2ReplaceLane { lane } => {
                                Instruction::Simd(SimdInstruction {
                                    opcode: SimdOpcode::I64x2ReplaceLane,
                                    immediate: SimdImmediate::Lane(lane),
                                })
                            }
                            Operator::F32x4ExtractLane { lane } => {
                                Instruction::Simd(SimdInstruction {
                                    opcode: SimdOpcode::F32x4ExtractLane,
                                    immediate: SimdImmediate::Lane(lane),
                                })
                            }
                            Operator::F32x4ReplaceLane { lane } => {
                                Instruction::Simd(SimdInstruction {
                                    opcode: SimdOpcode::F32x4ReplaceLane,
                                    immediate: SimdImmediate::Lane(lane),
                                })
                            }
                            Operator::F64x2ExtractLane { lane } => {
                                Instruction::Simd(SimdInstruction {
                                    opcode: SimdOpcode::F64x2ExtractLane,
                                    immediate: SimdImmediate::Lane(lane),
                                })
                            }
                            Operator::F64x2ReplaceLane { lane } => {
                                Instruction::Simd(SimdInstruction {
                                    opcode: SimdOpcode::F64x2ReplaceLane,
                                    immediate: SimdImmediate::Lane(lane),
                                })
                            }
                            Operator::I8x16Swizzle => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I8x16Swizzle,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I8x16Splat => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I8x16Splat,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I16x8Splat => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I16x8Splat,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I32x4Splat => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I32x4Splat,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I64x2Splat => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I64x2Splat,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::F32x4Splat => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::F32x4Splat,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::F64x2Splat => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::F64x2Splat,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I8x16Eq => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I8x16Eq,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I8x16Ne => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I8x16Ne,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I8x16LtS => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I8x16LtS,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I8x16LtU => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I8x16LtU,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I8x16GtS => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I8x16GtS,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I8x16GtU => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I8x16GtU,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I8x16LeS => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I8x16LeS,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I8x16LeU => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I8x16LeU,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I8x16GeS => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I8x16GeS,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I8x16GeU => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I8x16GeU,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I16x8Eq => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I16x8Eq,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I16x8Ne => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I16x8Ne,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I16x8LtS => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I16x8LtS,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I16x8LtU => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I16x8LtU,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I16x8GtS => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I16x8GtS,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I16x8GtU => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I16x8GtU,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I16x8LeS => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I16x8LeS,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I16x8LeU => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I16x8LeU,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I16x8GeS => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I16x8GeS,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I16x8GeU => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I16x8GeU,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I32x4Eq => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I32x4Eq,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I32x4Ne => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I32x4Ne,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I32x4LtS => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I32x4LtS,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I32x4LtU => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I32x4LtU,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I32x4GtS => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I32x4GtS,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I32x4GtU => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I32x4GtU,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I32x4LeS => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I32x4LeS,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I32x4LeU => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I32x4LeU,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I32x4GeS => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I32x4GeS,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I32x4GeU => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I32x4GeU,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I64x2Eq => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I64x2Eq,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I64x2Ne => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I64x2Ne,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I64x2LtS => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I64x2LtS,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I64x2GtS => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I64x2GtS,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I64x2LeS => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I64x2LeS,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I64x2GeS => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I64x2GeS,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::F32x4Eq => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::F32x4Eq,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::F32x4Ne => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::F32x4Ne,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::F32x4Lt => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::F32x4Lt,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::F32x4Gt => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::F32x4Gt,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::F32x4Le => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::F32x4Le,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::F32x4Ge => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::F32x4Ge,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::F64x2Eq => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::F64x2Eq,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::F64x2Ne => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::F64x2Ne,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::F64x2Lt => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::F64x2Lt,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::F64x2Gt => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::F64x2Gt,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::F64x2Le => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::F64x2Le,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::F64x2Ge => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::F64x2Ge,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::V128Not => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::V128Not,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::V128And => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::V128And,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::V128AndNot => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::V128AndNot,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::V128Or => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::V128Or,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::V128Xor => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::V128Xor,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::V128Bitselect => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::V128Bitselect,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::V128AnyTrue => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::V128AnyTrue,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I8x16Abs => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I8x16Abs,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I8x16Neg => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I8x16Neg,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I8x16Popcnt => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I8x16Popcnt,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I8x16AllTrue => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I8x16AllTrue,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I8x16Bitmask => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I8x16Bitmask,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I8x16NarrowI16x8S => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I8x16NarrowI16x8S,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I8x16NarrowI16x8U => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I8x16NarrowI16x8U,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I8x16Shl => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I8x16Shl,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I8x16ShrS => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I8x16ShrS,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I8x16ShrU => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I8x16ShrU,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I8x16Add => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I8x16Add,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I8x16AddSatS => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I8x16AddSatS,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I8x16AddSatU => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I8x16AddSatU,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I8x16Sub => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I8x16Sub,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I8x16SubSatS => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I8x16SubSatS,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I8x16SubSatU => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I8x16SubSatU,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I8x16MinS => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I8x16MinS,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I8x16MinU => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I8x16MinU,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I8x16MaxS => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I8x16MaxS,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I8x16MaxU => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I8x16MaxU,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I8x16AvgrU => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I8x16AvgrU,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I16x8ExtAddPairwiseI8x16S => {
                                Instruction::Simd(SimdInstruction {
                                    opcode: SimdOpcode::I16x8ExtAddPairwiseI8x16S,
                                    immediate: SimdImmediate::None,
                                })
                            }
                            Operator::I16x8ExtAddPairwiseI8x16U => {
                                Instruction::Simd(SimdInstruction {
                                    opcode: SimdOpcode::I16x8ExtAddPairwiseI8x16U,
                                    immediate: SimdImmediate::None,
                                })
                            }
                            Operator::I16x8Abs => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I16x8Abs,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I16x8Neg => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I16x8Neg,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I16x8Q15MulrSatS => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I16x8Q15MulrSatS,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I16x8AllTrue => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I16x8AllTrue,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I16x8Bitmask => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I16x8Bitmask,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I16x8NarrowI32x4S => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I16x8NarrowI32x4S,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I16x8NarrowI32x4U => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I16x8NarrowI32x4U,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I16x8ExtendLowI8x16S => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I16x8ExtendLowI8x16S,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I16x8ExtendHighI8x16S => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I16x8ExtendHighI8x16S,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I16x8ExtendLowI8x16U => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I16x8ExtendLowI8x16U,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I16x8ExtendHighI8x16U => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I16x8ExtendHighI8x16U,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I16x8Shl => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I16x8Shl,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I16x8ShrS => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I16x8ShrS,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I16x8ShrU => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I16x8ShrU,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I16x8Add => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I16x8Add,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I16x8AddSatS => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I16x8AddSatS,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I16x8AddSatU => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I16x8AddSatU,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I16x8Sub => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I16x8Sub,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I16x8SubSatS => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I16x8SubSatS,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I16x8SubSatU => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I16x8SubSatU,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I16x8Mul => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I16x8Mul,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I16x8MinS => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I16x8MinS,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I16x8MinU => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I16x8MinU,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I16x8MaxS => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I16x8MaxS,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I16x8MaxU => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I16x8MaxU,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I16x8AvgrU => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I16x8AvgrU,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I16x8ExtMulLowI8x16S => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I16x8ExtMulLowI8x16S,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I16x8ExtMulHighI8x16S => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I16x8ExtMulHighI8x16S,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I16x8ExtMulLowI8x16U => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I16x8ExtMulLowI8x16U,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I16x8ExtMulHighI8x16U => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I16x8ExtMulHighI8x16U,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I32x4ExtAddPairwiseI16x8S => {
                                Instruction::Simd(SimdInstruction {
                                    opcode: SimdOpcode::I32x4ExtAddPairwiseI16x8S,
                                    immediate: SimdImmediate::None,
                                })
                            }
                            Operator::I32x4ExtAddPairwiseI16x8U => {
                                Instruction::Simd(SimdInstruction {
                                    opcode: SimdOpcode::I32x4ExtAddPairwiseI16x8U,
                                    immediate: SimdImmediate::None,
                                })
                            }
                            Operator::I32x4Abs => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I32x4Abs,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I32x4Neg => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I32x4Neg,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I32x4AllTrue => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I32x4AllTrue,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I32x4Bitmask => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I32x4Bitmask,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I32x4ExtendLowI16x8S => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I32x4ExtendLowI16x8S,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I32x4ExtendHighI16x8S => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I32x4ExtendHighI16x8S,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I32x4ExtendLowI16x8U => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I32x4ExtendLowI16x8U,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I32x4ExtendHighI16x8U => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I32x4ExtendHighI16x8U,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I32x4Shl => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I32x4Shl,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I32x4ShrS => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I32x4ShrS,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I32x4ShrU => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I32x4ShrU,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I32x4Add => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I32x4Add,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I32x4Sub => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I32x4Sub,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I32x4Mul => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I32x4Mul,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I32x4MinS => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I32x4MinS,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I32x4MinU => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I32x4MinU,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I32x4MaxS => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I32x4MaxS,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I32x4MaxU => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I32x4MaxU,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I32x4DotI16x8S => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I32x4DotI16x8S,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I32x4ExtMulLowI16x8S => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I32x4ExtMulLowI16x8S,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I32x4ExtMulHighI16x8S => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I32x4ExtMulHighI16x8S,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I32x4ExtMulLowI16x8U => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I32x4ExtMulLowI16x8U,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I32x4ExtMulHighI16x8U => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I32x4ExtMulHighI16x8U,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I64x2Abs => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I64x2Abs,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I64x2Neg => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I64x2Neg,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I64x2AllTrue => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I64x2AllTrue,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I64x2Bitmask => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I64x2Bitmask,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I64x2ExtendLowI32x4S => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I64x2ExtendLowI32x4S,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I64x2ExtendHighI32x4S => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I64x2ExtendHighI32x4S,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I64x2ExtendLowI32x4U => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I64x2ExtendLowI32x4U,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I64x2ExtendHighI32x4U => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I64x2ExtendHighI32x4U,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I64x2Shl => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I64x2Shl,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I64x2ShrS => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I64x2ShrS,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I64x2ShrU => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I64x2ShrU,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I64x2Add => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I64x2Add,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I64x2Sub => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I64x2Sub,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I64x2Mul => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I64x2Mul,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I64x2ExtMulLowI32x4S => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I64x2ExtMulLowI32x4S,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I64x2ExtMulHighI32x4S => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I64x2ExtMulHighI32x4S,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I64x2ExtMulLowI32x4U => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I64x2ExtMulLowI32x4U,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I64x2ExtMulHighI32x4U => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I64x2ExtMulHighI32x4U,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::F32x4Ceil => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::F32x4Ceil,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::F32x4Floor => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::F32x4Floor,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::F32x4Trunc => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::F32x4Trunc,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::F32x4Nearest => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::F32x4Nearest,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::F32x4Abs => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::F32x4Abs,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::F32x4Neg => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::F32x4Neg,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::F32x4Sqrt => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::F32x4Sqrt,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::F32x4Add => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::F32x4Add,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::F32x4Sub => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::F32x4Sub,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::F32x4Mul => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::F32x4Mul,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::F32x4Div => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::F32x4Div,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::F32x4Min => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::F32x4Min,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::F32x4Max => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::F32x4Max,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::F32x4PMin => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::F32x4PMin,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::F32x4PMax => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::F32x4PMax,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::F64x2Ceil => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::F64x2Ceil,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::F64x2Floor => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::F64x2Floor,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::F64x2Trunc => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::F64x2Trunc,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::F64x2Nearest => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::F64x2Nearest,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::F64x2Abs => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::F64x2Abs,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::F64x2Neg => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::F64x2Neg,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::F64x2Sqrt => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::F64x2Sqrt,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::F64x2Add => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::F64x2Add,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::F64x2Sub => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::F64x2Sub,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::F64x2Mul => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::F64x2Mul,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::F64x2Div => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::F64x2Div,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::F64x2Min => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::F64x2Min,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::F64x2Max => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::F64x2Max,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::F64x2PMin => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::F64x2PMin,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::F64x2PMax => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::F64x2PMax,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I32x4TruncSatF32x4S => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I32x4TruncSatF32x4S,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I32x4TruncSatF32x4U => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I32x4TruncSatF32x4U,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::F32x4ConvertI32x4S => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::F32x4ConvertI32x4S,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::F32x4ConvertI32x4U => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::F32x4ConvertI32x4U,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I32x4TruncSatF64x2SZero => {
                                Instruction::Simd(SimdInstruction {
                                    opcode: SimdOpcode::I32x4TruncSatF64x2SZero,
                                    immediate: SimdImmediate::None,
                                })
                            }
                            Operator::I32x4TruncSatF64x2UZero => {
                                Instruction::Simd(SimdInstruction {
                                    opcode: SimdOpcode::I32x4TruncSatF64x2UZero,
                                    immediate: SimdImmediate::None,
                                })
                            }
                            Operator::F64x2ConvertLowI32x4S => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::F64x2ConvertLowI32x4S,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::F64x2ConvertLowI32x4U => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::F64x2ConvertLowI32x4U,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::F32x4DemoteF64x2Zero => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::F32x4DemoteF64x2Zero,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::F64x2PromoteLowF32x4 => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::F64x2PromoteLowF32x4,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I8x16RelaxedSwizzle => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I8x16RelaxedSwizzle,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I32x4RelaxedTruncF32x4S => {
                                Instruction::Simd(SimdInstruction {
                                    opcode: SimdOpcode::I32x4RelaxedTruncF32x4S,
                                    immediate: SimdImmediate::None,
                                })
                            }
                            Operator::I32x4RelaxedTruncF32x4U => {
                                Instruction::Simd(SimdInstruction {
                                    opcode: SimdOpcode::I32x4RelaxedTruncF32x4U,
                                    immediate: SimdImmediate::None,
                                })
                            }
                            Operator::I32x4RelaxedTruncF64x2SZero => {
                                Instruction::Simd(SimdInstruction {
                                    opcode: SimdOpcode::I32x4RelaxedTruncF64x2SZero,
                                    immediate: SimdImmediate::None,
                                })
                            }
                            Operator::I32x4RelaxedTruncF64x2UZero => {
                                Instruction::Simd(SimdInstruction {
                                    opcode: SimdOpcode::I32x4RelaxedTruncF64x2UZero,
                                    immediate: SimdImmediate::None,
                                })
                            }
                            Operator::F32x4RelaxedMadd => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::F32x4RelaxedMadd,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::F32x4RelaxedNmadd => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::F32x4RelaxedNmadd,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::F64x2RelaxedMadd => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::F64x2RelaxedMadd,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::F64x2RelaxedNmadd => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::F64x2RelaxedNmadd,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I8x16RelaxedLaneselect => {
                                Instruction::Simd(SimdInstruction {
                                    opcode: SimdOpcode::I8x16RelaxedLaneselect,
                                    immediate: SimdImmediate::None,
                                })
                            }
                            Operator::I16x8RelaxedLaneselect => {
                                Instruction::Simd(SimdInstruction {
                                    opcode: SimdOpcode::I16x8RelaxedLaneselect,
                                    immediate: SimdImmediate::None,
                                })
                            }
                            Operator::I32x4RelaxedLaneselect => {
                                Instruction::Simd(SimdInstruction {
                                    opcode: SimdOpcode::I32x4RelaxedLaneselect,
                                    immediate: SimdImmediate::None,
                                })
                            }
                            Operator::I64x2RelaxedLaneselect => {
                                Instruction::Simd(SimdInstruction {
                                    opcode: SimdOpcode::I64x2RelaxedLaneselect,
                                    immediate: SimdImmediate::None,
                                })
                            }
                            Operator::F32x4RelaxedMin => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::F32x4RelaxedMin,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::F32x4RelaxedMax => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::F32x4RelaxedMax,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::F64x2RelaxedMin => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::F64x2RelaxedMin,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::F64x2RelaxedMax => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::F64x2RelaxedMax,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I16x8RelaxedQ15mulrS => Instruction::Simd(SimdInstruction {
                                opcode: SimdOpcode::I16x8RelaxedQ15mulrS,
                                immediate: SimdImmediate::None,
                            }),
                            Operator::I16x8RelaxedDotI8x16I7x16S => {
                                Instruction::Simd(SimdInstruction {
                                    opcode: SimdOpcode::I16x8RelaxedDotI8x16I7x16S,
                                    immediate: SimdImmediate::None,
                                })
                            }
                            Operator::I32x4RelaxedDotI8x16I7x16AddS => {
                                Instruction::Simd(SimdInstruction {
                                    opcode: SimdOpcode::I32x4RelaxedDotI8x16I7x16AddS,
                                    immediate: SimdImmediate::None,
                                })
                            }
                            Operator::V128Load { memarg } => Instruction::SimdMemory {
                                operation: SimdMemoryOp::Load,
                                argument: MemoryArgument {
                                    memory: memarg.memory,
                                    offset: memarg.offset,
                                },
                            },
                            Operator::V128Store { memarg } => Instruction::SimdMemory {
                                operation: SimdMemoryOp::Store,
                                argument: MemoryArgument {
                                    memory: memarg.memory,
                                    offset: memarg.offset,
                                },
                            },
                            Operator::V128Load8x8S { memarg } => Instruction::SimdMemory {
                                operation: SimdMemoryOp::Extend {
                                    source_width: 1,
                                    signed: true,
                                },
                                argument: MemoryArgument {
                                    memory: memarg.memory,
                                    offset: memarg.offset,
                                },
                            },
                            Operator::V128Load8x8U { memarg } => Instruction::SimdMemory {
                                operation: SimdMemoryOp::Extend {
                                    source_width: 1,
                                    signed: false,
                                },
                                argument: MemoryArgument {
                                    memory: memarg.memory,
                                    offset: memarg.offset,
                                },
                            },
                            Operator::V128Load16x4S { memarg } => Instruction::SimdMemory {
                                operation: SimdMemoryOp::Extend {
                                    source_width: 2,
                                    signed: true,
                                },
                                argument: MemoryArgument {
                                    memory: memarg.memory,
                                    offset: memarg.offset,
                                },
                            },
                            Operator::V128Load16x4U { memarg } => Instruction::SimdMemory {
                                operation: SimdMemoryOp::Extend {
                                    source_width: 2,
                                    signed: false,
                                },
                                argument: MemoryArgument {
                                    memory: memarg.memory,
                                    offset: memarg.offset,
                                },
                            },
                            Operator::V128Load32x2S { memarg } => Instruction::SimdMemory {
                                operation: SimdMemoryOp::Extend {
                                    source_width: 4,
                                    signed: true,
                                },
                                argument: MemoryArgument {
                                    memory: memarg.memory,
                                    offset: memarg.offset,
                                },
                            },
                            Operator::V128Load32x2U { memarg } => Instruction::SimdMemory {
                                operation: SimdMemoryOp::Extend {
                                    source_width: 4,
                                    signed: false,
                                },
                                argument: MemoryArgument {
                                    memory: memarg.memory,
                                    offset: memarg.offset,
                                },
                            },
                            Operator::V128Load8Splat { memarg } => Instruction::SimdMemory {
                                operation: SimdMemoryOp::Splat { width: 1 },
                                argument: MemoryArgument {
                                    memory: memarg.memory,
                                    offset: memarg.offset,
                                },
                            },
                            Operator::V128Load8Lane { memarg, lane } => Instruction::SimdMemory {
                                operation: SimdMemoryOp::LoadLane { width: 1, lane },
                                argument: MemoryArgument {
                                    memory: memarg.memory,
                                    offset: memarg.offset,
                                },
                            },
                            Operator::V128Store8Lane { memarg, lane } => Instruction::SimdMemory {
                                operation: SimdMemoryOp::StoreLane { width: 1, lane },
                                argument: MemoryArgument {
                                    memory: memarg.memory,
                                    offset: memarg.offset,
                                },
                            },
                            Operator::V128Load16Splat { memarg } => Instruction::SimdMemory {
                                operation: SimdMemoryOp::Splat { width: 2 },
                                argument: MemoryArgument {
                                    memory: memarg.memory,
                                    offset: memarg.offset,
                                },
                            },
                            Operator::V128Load16Lane { memarg, lane } => Instruction::SimdMemory {
                                operation: SimdMemoryOp::LoadLane { width: 2, lane },
                                argument: MemoryArgument {
                                    memory: memarg.memory,
                                    offset: memarg.offset,
                                },
                            },
                            Operator::V128Store16Lane { memarg, lane } => Instruction::SimdMemory {
                                operation: SimdMemoryOp::StoreLane { width: 2, lane },
                                argument: MemoryArgument {
                                    memory: memarg.memory,
                                    offset: memarg.offset,
                                },
                            },
                            Operator::V128Load32Splat { memarg } => Instruction::SimdMemory {
                                operation: SimdMemoryOp::Splat { width: 4 },
                                argument: MemoryArgument {
                                    memory: memarg.memory,
                                    offset: memarg.offset,
                                },
                            },
                            Operator::V128Load32Lane { memarg, lane } => Instruction::SimdMemory {
                                operation: SimdMemoryOp::LoadLane { width: 4, lane },
                                argument: MemoryArgument {
                                    memory: memarg.memory,
                                    offset: memarg.offset,
                                },
                            },
                            Operator::V128Store32Lane { memarg, lane } => Instruction::SimdMemory {
                                operation: SimdMemoryOp::StoreLane { width: 4, lane },
                                argument: MemoryArgument {
                                    memory: memarg.memory,
                                    offset: memarg.offset,
                                },
                            },
                            Operator::V128Load64Splat { memarg } => Instruction::SimdMemory {
                                operation: SimdMemoryOp::Splat { width: 8 },
                                argument: MemoryArgument {
                                    memory: memarg.memory,
                                    offset: memarg.offset,
                                },
                            },
                            Operator::V128Load64Lane { memarg, lane } => Instruction::SimdMemory {
                                operation: SimdMemoryOp::LoadLane { width: 8, lane },
                                argument: MemoryArgument {
                                    memory: memarg.memory,
                                    offset: memarg.offset,
                                },
                            },
                            Operator::V128Store64Lane { memarg, lane } => Instruction::SimdMemory {
                                operation: SimdMemoryOp::StoreLane { width: 8, lane },
                                argument: MemoryArgument {
                                    memory: memarg.memory,
                                    offset: memarg.offset,
                                },
                            },
                            Operator::V128Load32Zero { memarg } => Instruction::SimdMemory {
                                operation: SimdMemoryOp::Zero { width: 4 },
                                argument: MemoryArgument {
                                    memory: memarg.memory,
                                    offset: memarg.offset,
                                },
                            },
                            Operator::V128Load64Zero { memarg } => Instruction::SimdMemory {
                                operation: SimdMemoryOp::Zero { width: 8 },
                                argument: MemoryArgument {
                                    memory: memarg.memory,
                                    offset: memarg.offset,
                                },
                            },
                            Operator::I32Eqz => Instruction::I32Eqz,
                            Operator::I64Eqz => Instruction::I64Eqz,
                            Operator::I32Clz => Instruction::I32Unary(IntegerUnary::Clz),
                            Operator::I32Ctz => Instruction::I32Unary(IntegerUnary::Ctz),
                            Operator::I32Popcnt => Instruction::I32Unary(IntegerUnary::Popcnt),
                            Operator::I64Clz => Instruction::I64Unary(IntegerUnary::Clz),
                            Operator::I64Ctz => Instruction::I64Unary(IntegerUnary::Ctz),
                            Operator::I64Popcnt => Instruction::I64Unary(IntegerUnary::Popcnt),
                            Operator::I32WrapI64 => {
                                Instruction::IntegerConvert(IntegerConversion::I32WrapI64)
                            }
                            Operator::I64ExtendI32S => {
                                Instruction::IntegerConvert(IntegerConversion::I64ExtendI32S)
                            }
                            Operator::I64ExtendI32U => {
                                Instruction::IntegerConvert(IntegerConversion::I64ExtendI32U)
                            }
                            Operator::I32Extend8S => {
                                Instruction::IntegerConvert(IntegerConversion::I32Extend8S)
                            }
                            Operator::I32Extend16S => {
                                Instruction::IntegerConvert(IntegerConversion::I32Extend16S)
                            }
                            Operator::I64Extend8S => {
                                Instruction::IntegerConvert(IntegerConversion::I64Extend8S)
                            }
                            Operator::I64Extend16S => {
                                Instruction::IntegerConvert(IntegerConversion::I64Extend16S)
                            }
                            Operator::I64Extend32S => {
                                Instruction::IntegerConvert(IntegerConversion::I64Extend32S)
                            }
                            Operator::I64Add => Instruction::I64Binary(IntegerBinary::Add),
                            Operator::I64Sub => Instruction::I64Binary(IntegerBinary::Sub),
                            Operator::I64Mul => Instruction::I64Binary(IntegerBinary::Mul),
                            Operator::I64DivS => Instruction::I64Binary(IntegerBinary::DivS),
                            Operator::I64DivU => Instruction::I64Binary(IntegerBinary::DivU),
                            Operator::I64RemS => Instruction::I64Binary(IntegerBinary::RemS),
                            Operator::I64RemU => Instruction::I64Binary(IntegerBinary::RemU),
                            Operator::I64And => Instruction::I64Binary(IntegerBinary::And),
                            Operator::I64Or => Instruction::I64Binary(IntegerBinary::Or),
                            Operator::I64Xor => Instruction::I64Binary(IntegerBinary::Xor),
                            Operator::I64Shl => Instruction::I64Binary(IntegerBinary::Shl),
                            Operator::I64ShrS => Instruction::I64Binary(IntegerBinary::ShrS),
                            Operator::I64ShrU => Instruction::I64Binary(IntegerBinary::ShrU),
                            Operator::I64Rotl => Instruction::I64Binary(IntegerBinary::Rotl),
                            Operator::I64Rotr => Instruction::I64Binary(IntegerBinary::Rotr),
                            Operator::I64Eq => Instruction::I64Binary(IntegerBinary::Eq),
                            Operator::I64Ne => Instruction::I64Binary(IntegerBinary::Ne),
                            Operator::I64LtS => Instruction::I64Binary(IntegerBinary::LtS),
                            Operator::I64LtU => Instruction::I64Binary(IntegerBinary::LtU),
                            Operator::I64GtS => Instruction::I64Binary(IntegerBinary::GtS),
                            Operator::I64GtU => Instruction::I64Binary(IntegerBinary::GtU),
                            Operator::I64LeS => Instruction::I64Binary(IntegerBinary::LeS),
                            Operator::I64LeU => Instruction::I64Binary(IntegerBinary::LeU),
                            Operator::I64GeS => Instruction::I64Binary(IntegerBinary::GeS),
                            Operator::I64GeU => Instruction::I64Binary(IntegerBinary::GeU),
                            Operator::I32Add => Instruction::I32Binary(IntegerBinary::Add),
                            Operator::I32Sub => Instruction::I32Binary(IntegerBinary::Sub),
                            Operator::I32Mul => Instruction::I32Binary(IntegerBinary::Mul),
                            Operator::I32DivS => Instruction::I32Binary(IntegerBinary::DivS),
                            Operator::I32DivU => Instruction::I32Binary(IntegerBinary::DivU),
                            Operator::I32RemS => Instruction::I32Binary(IntegerBinary::RemS),
                            Operator::I32RemU => Instruction::I32Binary(IntegerBinary::RemU),
                            Operator::I32And => Instruction::I32Binary(IntegerBinary::And),
                            Operator::I32Or => Instruction::I32Binary(IntegerBinary::Or),
                            Operator::I32Xor => Instruction::I32Binary(IntegerBinary::Xor),
                            Operator::I32Shl => Instruction::I32Binary(IntegerBinary::Shl),
                            Operator::I32ShrS => Instruction::I32Binary(IntegerBinary::ShrS),
                            Operator::I32ShrU => Instruction::I32Binary(IntegerBinary::ShrU),
                            Operator::I32Rotl => Instruction::I32Binary(IntegerBinary::Rotl),
                            Operator::I32Rotr => Instruction::I32Binary(IntegerBinary::Rotr),
                            Operator::I32Eq => Instruction::I32Binary(IntegerBinary::Eq),
                            Operator::I32Ne => Instruction::I32Binary(IntegerBinary::Ne),
                            Operator::I32LtS => Instruction::I32Binary(IntegerBinary::LtS),
                            Operator::I32LtU => Instruction::I32Binary(IntegerBinary::LtU),
                            Operator::I32GtS => Instruction::I32Binary(IntegerBinary::GtS),
                            Operator::I32GtU => Instruction::I32Binary(IntegerBinary::GtU),
                            Operator::I32LeS => Instruction::I32Binary(IntegerBinary::LeS),
                            Operator::I32LeU => Instruction::I32Binary(IntegerBinary::LeU),
                            Operator::I32GeS => Instruction::I32Binary(IntegerBinary::GeS),
                            Operator::I32GeU => Instruction::I32Binary(IntegerBinary::GeU),
                            _ => match crate::gc_decode::decoding::decode(&op)? {
                                Some(operation) => Instruction::Gc(operation),
                                None => {
                                    return Err(Error::Unsupported {
                                        feature: "instruction",
                                        offset: Some(offset),
                                    })
                                }
                            },
                        };
                        code.push(LocatedInstruction { offset, operation });
                    }
                    /*
                    任意标签分支均保留显式函数标签；分类沿解码循环累计，不额外扫描指令。
                    */
                    let implicit_function_label = controls.is_empty() && !has_label_branch;
                    let function = Function {
                        #[cfg(feature = "register-interpreter")]
                        register: None,
                        signature,
                        implicit_function_label,
                        locals,
                        code,
                        controls,
                        branch_tables,
                        handlers,
                    };
                    #[cfg(feature = "register-interpreter")]
                    let function = {
                        let mut function = function;
                        function.register =
                            crate::execution::register::translate::compiler::compile(
                                &function,
                                module.signature(signature)?,
                            );
                        function
                    };
                    module.functions.push(function);
                }
                _ => {
                    return Err(Error::Unsupported {
                        feature: "module section",
                        offset: None,
                    })
                }
            }
        }
        Ok(module)
    }
}

/*!
官方 WAST 逐指令执行器保留实例状态和原始断言位置；未支持指令明确导致完整验收失败。
*/
mod runner {
    use ngwi_interpreter::{
        ExternAddress, HostError, HostFunctions, InstanceId, InstanceLimits,
        InterpreterError as Error, Limits, MemoryType, Module, ReferenceKind, ReferenceType,
        ReferenceValue as Ref, Store, TableType, Trap, Value, ValueType,
    };
    #[cfg(feature = "native-jit")]
    use ngwi_native as _;
    use serde_json::json;
    use std::collections::BTreeMap;
    use std::error::Error as StdError;
    use std::path::Path;
    use wast::core::{NanPattern, V128Pattern, WastArgCore as A, WastRetCore as R};
    use wast::token::{Index, F32, F64};
    use wast::{Wast, WastArg, WastDirective as D, WastExecute as E, WastInvoke, WastRet};
    use {ngwi_logger as _, thiserror as _, wat as _};

    enum Prepared {
        Module(Box<Module>),
        Encoding(String),
        Validation { message: String, malformed: bool },
        Unsupported(String),
        Failed(String),
    }

    enum ExecutionFailure {
        Engine(Error),
        Harness(String),
    }

    impl std::fmt::Display for ExecutionFailure {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            match self {
                Self::Engine(error) => write!(f, "{error:?}; {error}"),
                Self::Harness(error) => write!(f, "{error}"),
            }
        }
    }

    fn limits() -> Limits {
        Limits {
            fuel: 100_000_000,
            max_call_depth: 512,
            max_stack_values: 100000,
        }
    }
    fn resources() -> InstanceLimits {
        InstanceLimits {
            max_memory_bytes: 128 * 1024 * 1024,
            max_memories: 4096,
            max_table_elements: 1000000,
            max_tables: 4096,
            max_gc_objects: 1000000,
            max_gc_values: 1000000,
        }
    }
    fn print(arguments: &[Value]) -> Result<Vec<Value>, HostError> {
        if arguments.len() > 2 {
            return Err(HostError::WrongArguments);
        }
        Ok(Vec::new())
    }
    fn hosts() -> Result<HostFunctions, HostError> {
        let mut hosts = HostFunctions::new();
        for (name, params) in [
            ("print", vec![]),
            ("print_i32", vec![ValueType::I32]),
            ("print_i64", vec![ValueType::I64]),
            ("print_f32", vec![ValueType::F32]),
            ("print_f64", vec![ValueType::F64]),
            ("print_i32_f32", vec![ValueType::I32, ValueType::F32]),
            ("print_f64_f64", vec![ValueType::F64, ValueType::F64]),
        ] {
            hosts.define("spectest", name, params, vec![], print)?;
        }
        Ok(hosts)
    }
    fn install_spectest<'module>(
        store: &mut Store<'module>,
        hosts: &'module HostFunctions,
    ) -> Result<(), Error> {
        for name in [
            "print",
            "print_i32",
            "print_i64",
            "print_f32",
            "print_f64",
            "print_i32_f32",
            "print_f64_f64",
        ] {
            let host = hosts
                .resolve("spectest", name)
                .ok_or(Error::Invariant("spectest host definition"))?;
            store.define_host("spectest", name, host)?;
        }
        let memory = store.define_memory(MemoryType {
            is64: false,
            minimum: 1,
            maximum: Some(2),
        })?;
        store.define_external("spectest", "memory", ExternAddress::Memory(memory))?;
        let table = store.define_table(
            TableType {
                is64: false,
                minimum: 10,
                maximum: Some(20),
                element: ReferenceType {
                    nullable: true,
                    kind: ReferenceKind::Function,
                },
            },
            Ref::Null(ReferenceKind::Function),
        )?;
        store.define_external("spectest", "table", ExternAddress::Table(table))?;
        let table64 = store.define_table(
            TableType {
                is64: true,
                minimum: 10,
                maximum: Some(20),
                element: ReferenceType {
                    nullable: true,
                    kind: ReferenceKind::Function,
                },
            },
            Ref::Null(ReferenceKind::Function),
        )?;
        store.define_external("spectest", "table64", ExternAddress::Table(table64))?;
        for (name, ty, value) in [
            ("global_i32", ValueType::I32, Value::I32(666)),
            ("global_i64", ValueType::I64, Value::I64(666)),
            ("global_f32", ValueType::F32, Value::F32(666.6)),
            ("global_f64", ValueType::F64, Value::F64(666.6)),
        ] {
            let global = store.define_global(ty, false, value)?;
            store.define_external("spectest", name, ExternAddress::Global(global))?;
        }
        Ok(())
    }
    fn execution_instance(
        exec: &E<'_>,
        current: Option<usize>,
        names: &BTreeMap<String, usize>,
        instances: &[Option<InstanceId>],
    ) -> Result<Option<InstanceId>, String> {
        let name = match exec {
            E::Invoke(call) => call.module,
            E::Get { module, .. } => *module,
            E::Wat(_) => return Ok(None),
        };
        let index = instance_index(name, current, names)?;
        Ok(instances.get(index).and_then(|id| *id))
    }
    /*
    解析依赖将宿主五万局部变量上限与规范 u32 总数溢出映射为同一消息；
    重新读取编码；局部变量总数超过 u32 时将该消息判为二进制语法错误。
    */
    fn local_count_overflow(bytes: &[u8]) -> bool {
        for payload in wasmparser::Parser::new(0).parse_all(bytes) {
            let Ok(wasmparser::Payload::CodeSectionEntry(body)) = payload else {
                continue;
            };
            let mut reader = body.get_binary_reader();
            let Ok(declarations) = reader.read_var_u32() else {
                return false;
            };
            let mut total = 0u64;
            for _ in 0..declarations {
                let Ok(count) = reader.read_var_u32() else {
                    return false;
                };
                if reader.read::<wasmparser::ValType>().is_err() {
                    return false;
                }
                let Some(next) = total.checked_add(u64::from(count)) else {
                    return true;
                };
                total = next;
            }
            if total > u64::from(u32::MAX) {
                return true;
            }
        }
        false
    }
    fn prepare(bytes: Result<Vec<u8>, wast::Error>) -> Prepared {
        let bytes = match bytes {
            Ok(bytes) => bytes,
            Err(error) => return Prepared::Encoding(error.to_string()),
        };
        let malformed = wasmparser::Parser::new(0)
            .parse_all(&bytes)
            .any(|payload| payload.is_err());
        match Module::load(&bytes) {
            Ok(module) => Prepared::Module(Box::new(module)),
            Err(Error::Validation(error)) => Prepared::Validation {
                malformed: malformed
                    || (error.message() == "too many locals: locals exceed maximum"
                        && local_count_overflow(&bytes)),
                message: Error::Validation(error).to_string(),
            },
            Err(error @ Error::Unsupported { .. }) => Prepared::Unsupported(error.to_string()),
            Err(error) => Prepared::Failed(error.to_string()),
        }
    }
    fn module(prepared: &[Prepared], index: usize) -> Result<&Module, String> {
        match prepared.get(index) {
            Some(Prepared::Module(module)) => Ok(module),
            Some(Prepared::Unsupported(message)) => Err(format!("unsupported: {message}")),
            Some(Prepared::Encoding(message) | Prepared::Failed(message)) => {
                Err(message.to_owned())
            }
            Some(Prepared::Validation { message, .. }) => Err(message.to_owned()),
            None => Err("prepared module not found".to_owned()),
        }
    }
    fn instance_index(
        id: Option<wast::token::Id<'_>>,
        current: Option<usize>,
        names: &BTreeMap<String, usize>,
    ) -> Result<usize, String> {
        match id {
            Some(id) => names
                .get(id.name())
                .copied()
                .ok_or_else(|| format!("module instance not found: {}", id.name())),
            None => current.ok_or_else(|| "current module instance not found".to_owned()),
        }
    }
    fn argument(argument: &WastArg<'_>) -> Result<Value, String> {
        let WastArg::Core(argument) = argument else {
            return Err("unsupported: component argument".to_owned());
        };
        Ok(match argument {
            A::I32(value) => Value::I32(*value),
            A::I64(value) => Value::I64(*value),
            A::F32(value) => Value::F32(f32::from_bits(value.bits)),
            A::F64(value) => Value::F64(f64::from_bits(value.bits)),
            A::V128(value) => Value::V128(value.to_le_bytes()),
            A::RefNull(_) => Value::Ref(Ref::Null(ReferenceKind::Any)),
            A::RefExtern(value) => Value::Ref(Ref::External(u64::from(*value))),
            A::RefHost(value) => Value::Ref(Ref::AnyExternal(u64::from(*value))),
        })
    }
    fn invoke(
        call: &WastInvoke<'_>,
        instances: &[Option<InstanceId>],
        store: &mut Store<'_>,
        current: Option<usize>,
        names: &BTreeMap<String, usize>,
    ) -> Result<Vec<Value>, ExecutionFailure> {
        let index =
            instance_index(call.module, current, names).map_err(ExecutionFailure::Harness)?;
        let instance = instances
            .get(index)
            .and_then(|instance| *instance)
            .ok_or_else(|| ExecutionFailure::Harness("module instance unavailable".to_owned()))?;
        let arguments = call
            .args
            .iter()
            .map(argument)
            .collect::<Result<Vec<_>, _>>()
            .map_err(ExecutionFailure::Harness)?;
        store
            .invoke(instance, call.name, &arguments, limits())
            .map_err(execution_failure)
    }
    fn execute(
        exec: &E<'_>,
        instances: &[Option<InstanceId>],
        store: &mut Store<'_>,
        current: Option<usize>,
        names: &BTreeMap<String, usize>,
    ) -> Result<Vec<Value>, ExecutionFailure> {
        match exec {
            E::Invoke(call) => invoke(call, instances, store, current, names),
            E::Get { module, global, .. } => {
                let index =
                    instance_index(*module, current, names).map_err(ExecutionFailure::Harness)?;
                let instance = instances
                    .get(index)
                    .and_then(|instance| *instance)
                    .ok_or_else(|| {
                        ExecutionFailure::Harness("module instance unavailable".to_owned())
                    })?;
                let address = store.export(instance, global).map_err(execution_failure)?;
                let ExternAddress::Global(address) = address else {
                    return Err(ExecutionFailure::Harness(
                        "export is not a global".to_owned(),
                    ));
                };
                store
                    .get_global(address)
                    .map(|value| vec![value])
                    .map_err(execution_failure)
            }
            E::Wat(_) => Err(ExecutionFailure::Harness(
                "unsupported: inline module execute".to_owned(),
            )),
        }
    }
    fn f32_matches(bits: u32, expected: &NanPattern<F32>) -> bool {
        match expected {
            NanPattern::CanonicalNan => bits & 0x7fff_ffff == 0x7fc0_0000,
            NanPattern::ArithmeticNan => bits & 0x7fc0_0000 == 0x7fc0_0000,
            NanPattern::Value(value) => bits == value.bits,
        }
    }
    fn f64_matches(bits: u64, expected: &NanPattern<F64>) -> bool {
        match expected {
            NanPattern::CanonicalNan => bits & 0x7fff_ffff_ffff_ffff == 0x7ff8_0000_0000_0000,
            NanPattern::ArithmeticNan => bits & 0x7ff8_0000_0000_0000 == 0x7ff8_0000_0000_0000,
            NanPattern::Value(value) => bits == value.bits,
        }
    }
    fn vector_matches(bytes: &[u8; 16], expected: &V128Pattern) -> Result<bool, String> {
        Ok(match expected {
            V128Pattern::I8x16(values) => bytes
                .iter()
                .zip(values)
                .all(|(actual, expected)| i8::from_le_bytes([*actual]) == *expected),
            V128Pattern::I16x8(values) => bytes
                .as_chunks::<2>()
                .0
                .iter()
                .zip(values)
                .all(|(actual, expected)| *actual == expected.to_le_bytes()),
            V128Pattern::I32x4(values) => bytes
                .as_chunks::<4>()
                .0
                .iter()
                .zip(values)
                .all(|(actual, expected)| *actual == expected.to_le_bytes()),
            V128Pattern::I64x2(values) => bytes
                .as_chunks::<8>()
                .0
                .iter()
                .zip(values)
                .all(|(actual, expected)| *actual == expected.to_le_bytes()),
            V128Pattern::F32x4(values) => {
                for (actual, expected) in bytes.as_chunks::<4>().0.iter().zip(values) {
                    let bits = u32::from_le_bytes(*actual);
                    if !f32_matches(bits, expected) {
                        return Ok(false);
                    }
                }
                true
            }
            V128Pattern::F64x2(values) => {
                for (actual, expected) in bytes.as_chunks::<8>().0.iter().zip(values) {
                    let bits = u64::from_le_bytes(*actual);
                    if !f64_matches(bits, expected) {
                        return Ok(false);
                    }
                }
                true
            }
        })
    }
    fn result_matches(
        value: Value,
        expected: &R<'_>,
        store: &Store<'_>,
        instance: Option<InstanceId>,
    ) -> Result<bool, String> {
        Ok(match (value, expected) {
            (Value::I32(actual), R::I32(expected)) => actual == *expected,
            (Value::I64(actual), R::I64(expected)) => actual == *expected,
            (Value::F32(actual), R::F32(expected)) => f32_matches(actual.to_bits(), expected),
            (Value::F64(actual), R::F64(expected)) => f64_matches(actual.to_bits(), expected),
            (Value::V128(actual), R::V128(expected)) => vector_matches(&actual, expected)?,
            (Value::Ref(Ref::Null(_)), R::RefNull(_)) => true,
            (Value::Ref(Ref::External(actual)), R::RefExtern(expected)) => {
                expected.is_none_or(|expected| actual == u64::from(expected))
            }
            (Value::Ref(Ref::WrappedExternal(_)), R::RefExtern(None)) => true,
            (Value::Ref(Ref::AnyExternal(actual)), R::RefHost(expected)) => {
                actual == u64::from(*expected)
            }
            (Value::Ref(Ref::Function(actual)), R::RefFunc(None)) => {
                let _ = actual;
                true
            }
            (Value::Ref(Ref::Function(actual)), R::RefFunc(Some(Index::Num(expected, _)))) => {
                let instance = instance.ok_or("expected function reference instance missing")?;
                store
                    .function_reference(instance, *expected)
                    .map_err(|error| error.to_string())?
                    == Ref::Function(actual)
            }
            (_, R::RefFunc(Some(Index::Id(_)))) => {
                return Err("unsupported: named ref.func expected value".to_owned())
            }
            (
                Value::Ref(
                    Ref::I31(_) | Ref::Struct { .. } | Ref::Array { .. } | Ref::AnyExternal(_),
                ),
                R::RefAny,
            ) => true,
            (Value::Ref(Ref::I31(_) | Ref::Struct { .. } | Ref::Array { .. }), R::RefEq) => true,
            (Value::Ref(Ref::Array { .. }), R::RefArray)
            | (Value::Ref(Ref::Struct { .. }), R::RefStruct)
            | (Value::Ref(Ref::I31(_)), R::RefI31) => true,
            (value, R::Either(cases)) => {
                for case in cases {
                    if result_matches(value, case, store, instance)? {
                        return Ok(true);
                    }
                }
                false
            }
            _ => false,
        })
    }
    fn return_matches(
        values: &[Value],
        expected: &[WastRet<'_>],
        store: &Store<'_>,
        instance: Option<InstanceId>,
    ) -> Result<bool, String> {
        if values.len() != expected.len() {
            return Ok(false);
        }
        for (value, expected) in values.iter().zip(expected) {
            let WastRet::Core(expected) = expected else {
                return Err("unsupported: component expected result".to_owned());
            };
            if !result_matches(*value, expected, store, instance)? {
                return Ok(false);
            }
        }
        Ok(true)
    }
    fn execution_failure(error: Error) -> ExecutionFailure {
        let (kind, function, offset) = match &error {
            Error::Trap {
                kind,
                function,
                offset,
            } => (Some(format!("{kind:?}")), Some(*function), Some(*offset)),
            Error::Instantiation(kind) => (Some(format!("{kind:?}")), None, None),
            _ => (None, None, None),
        };
        println!(
            "{}",
            json!({"kind":"wast_execution_failure","engine_error":format!("{error:?}"),"trap_kind":kind,"function":function,"offset":offset})
        );
        ExecutionFailure::Engine(error)
    }
    fn trap_matches(error: &ExecutionFailure, message: &str) -> Result<bool, String> {
        let expected = match message {
            "unreachable" => Trap::Unreachable,
            "integer divide by zero" => Trap::IntegerDivisionByZero,
            "integer overflow" => Trap::IntegerOverflow,
            "invalid conversion to integer" => Trap::InvalidConversionToInteger,
            "out of bounds memory access" => Trap::MemoryOutOfBounds,
            "out of bounds table access" | "undefined element" => Trap::TableOutOfBounds,
            "uninitialized element"
            | "null function"
            | "null function reference"
            | "null reference"
            | "null array reference"
            | "null struct reference"
            | "null structure reference"
            | "null i31 reference" => Trap::NullReference,
            "indirect call type mismatch" => Trap::IndirectCallTypeMismatch,
            "out of bounds array access" => Trap::ArrayOutOfBounds,
            "cast failure" => Trap::CastFailure,
            message
                if message
                    .strip_prefix("uninitialized element ")
                    .is_some_and(|index| index.parse::<u32>().is_ok()) =>
            {
                Trap::NullReference
            }
            _ => return Err(format!("unsupported: expected trap category {message}")),
        };
        let actual = match error {
            ExecutionFailure::Engine(Error::Trap { kind, .. } | Error::Instantiation(kind)) => {
                Some(*kind)
            }
            _ => None,
        };
        Ok(actual == Some(expected))
    }
    fn grammar_rejection(message: &str) -> bool {
        let message = message
            .strip_prefix("module validation failed: ")
            .unwrap_or(message);
        /*
        分类只覆盖已定位的二进制语法失败：LEB 表示边界、编码字段、缺失终结符、
        解码上下文要求的数据计数与局部总数；旧异常操作码不属于固定 Core 语法。
        类型栈、引用子类型及导入验证错误不能以此判为 malformed。
        */
        let prefixes = [
            "magic header not detected",
            "unknown binary version",
            "unexpected end-of-file",
            "unexpected end of section",
            "unexpected end of function",
            "section too large",
            "section size mismatch",
            "section out of order",
            "function/code section have inconsistent lengths",
            "invalid leading byte",
            "invalid value type",
            "invalid reference type",
            "invalid heap type",
            "invalid block type",
            "invalid mutability",
            "invalid flags byte",
            "invalid limit flags",
            "invalid memory limits flags",
            "invalid table limits flags",
            "invalid external kind",
            "invalid import kind",
            "invalid export kind",
            "invalid tag kind",
            "invalid UTF-8 encoding",
            "malformed UTF-8 encoding",
            "integer representation too long",
            "integer too large",
            "illegal opcode",
            "unknown opcode",
            "trailing bytes at end of section",
            "trailing bytes at end of function",
            "malformed global flags",
            "malformed section id:",
            "malformed reference type",
            "malformed mutability byte for field type",
            "invalid table resizable limits flags",
            "control frames remain at end of function body or expression",
            "data count section required",
            "malformed memop alignment: alignment too large",
            "legacy_exceptions feature required for catch instruction",
            "legacy_exceptions feature required for catch_all instruction",
            "invalid var_u32: integer representation too long",
            "invalid var_u32: integer too large",
            "invalid var_u64: integer representation too long",
            "invalid var_u64: integer too large",
            "invalid var_i32: integer representation too long",
            "invalid var_i32: integer too large",
            "invalid var_i64: integer representation too long",
            "invalid var_i64: integer too large",
        ];
        prefixes.iter().any(|prefix| message.starts_with(prefix))
    }
    fn record(index: usize, line: usize, status: &str, detail: &str) {
        println!(
            "{}",
            json!({"kind":"wast_directive","directive":index,"line":line,"status":status,"detail":detail})
        );
    }
    struct DirectiveState<'module> {
        store: Store<'module>,
        instances: Vec<Option<InstanceId>>,
        names: BTreeMap<String, usize>,
        definitions: BTreeMap<String, usize>,
        registrations: BTreeMap<String, usize>,
        current: Option<usize>,
        last_definition: Option<usize>,
    }
    fn execute_directive<'module>(
        directive: &D<'_>,
        slot: Option<usize>,
        prepared: &'module [Prepared],
        state: &mut DirectiveState<'module>,
    ) -> Result<String, String> {
        match directive{
                D::Module(quote)|D::ModuleDefinition(quote)=>{
                    let slot=slot.ok_or("prepared module slot missing")?;state.last_definition=Some(slot);
                    if let Some(name)=quote.name(){state.definitions.insert(name.name().to_owned(),slot);}
                    if matches!(directive,D::ModuleDefinition(_)){module(prepared,slot).map(|_|"module validated without instantiation".to_owned())}else{
                        state.current=None;if let Some(name)=quote.name(){state.names.remove(name.name());}
                        match module(prepared,slot){
                            Ok(module)=>match state.store.instantiate(module,limits()){
                                Ok(instance)=>{let position=state.instances.len();state.instances.push(Some(instance));state.current=Some(position);if let Some(name)=quote.name(){state.names.insert(name.name().to_owned(),position);}Ok("module instantiated".to_owned())}
                                Err(error)=>Err(error.to_string()),
                            },Err(error)=>Err(error),
                        }
                    }
                }
                D::ModuleInstance{instance,module:name,..}=>{
                    state.current=None;if let Some(name)=instance{state.names.remove(name.name());}
                    let slot=match name{Some(name)=>state.definitions.get(name.name()).copied(),None=>state.last_definition};
                    match slot.and_then(|slot|prepared.get(slot)){
                        Some(Prepared::Module(module))=>match state.store.instantiate(module,limits()){
                            Ok(value)=>{let position=state.instances.len();state.instances.push(Some(value));state.current=Some(position);if let Some(name)=instance{state.names.insert(name.name().to_owned(),position);}Ok("module instance created".to_owned())},Err(error)=>Err(error.to_string()),
                        },_=>Err("module definition unavailable".to_owned()),
                    }
                }
                D::Register{name,module,..}=>match instance_index(*module,state.current,&state.names){Ok(instance)=>{let id=state.instances.get(instance).and_then(|id|*id).ok_or("registration instance unavailable")?;match state.store.register(name,id){Ok(())=>{state.registrations.insert((*name).to_owned(),instance);Ok("module registered".to_owned())},Err(error)=>Err(error.to_string())}},Err(error)=>Err(error)},
                D::Invoke(call)=>invoke(call,&state.instances,&mut state.store,state.current,&state.names).map(|value|format!("{value:?}")).map_err(|error|error.to_string()),
                D::AssertReturn{exec,results,..}=>match execute(exec,&state.instances,&mut state.store,state.current,&state.names){Ok(actual)=>match return_matches(&actual,results,&state.store,execution_instance(exec,state.current,&state.names,&state.instances)?){Ok(true)=>Ok(format!("{actual:?}")),Ok(false)=>Err(format!("result mismatch: actual {actual:?}; expected {results:?}")),Err(error)=>Err(error)},Err(error)=>Err(error.to_string())},
                D::AssertTrap{exec,message,..}=>{
                    let actual=if matches!(exec,E::Wat(_)){let slot=slot.ok_or("inline module slot missing")?;match module(prepared,slot){Ok(module)=>state.store.instantiate(module,limits()).map(|_|Vec::new()).map_err(execution_failure),Err(error)=>Err(ExecutionFailure::Harness(error))}}else{execute(exec,&state.instances,&mut state.store,state.current,&state.names)};
                    match actual{Err(error)=>match trap_matches(&error,message){Ok(true)=>Ok(error.to_string()),Ok(false)=>Err(format!("trap mismatch: actual {error}; expected {message}")),Err(error)=>Err(error)},Ok(actual)=>Err(format!("expected trap {message}; actual {actual:?}"))}
                }
                D::AssertExhaustion{call,..}=>match invoke(call,&state.instances,&mut state.store,state.current,&state.names){Err(error@ExecutionFailure::Engine(Error::Resource("call depth")))=>Ok(error.to_string()),Err(error)=>Err(format!("unexpected exhaustion result: {error}")),Ok(actual)=>Err(format!("expected exhaustion; actual {actual:?}"))},
                D::AssertInvalid{..}=>match slot.and_then(|slot|prepared.get(slot)){Some(Prepared::Validation{message,..})=>Ok(message.to_owned()),Some(Prepared::Unsupported(message))=>Err(format!("unsupported: invalid assertion not established: {message}")),_=>Err("expected validation rejection".to_owned())},
                D::AssertMalformed{..}=>match slot.and_then(|slot|prepared.get(slot)){Some(Prepared::Encoding(message))|Some(Prepared::Validation{message,malformed:true})=>Ok(message.to_owned()),Some(Prepared::Validation{message,..}) if grammar_rejection(message)=>Ok(message.to_owned()),Some(Prepared::Validation{message,..})=>Err(format!("unsupported: syntax versus validation rejection is not distinguishable: {message}")),Some(Prepared::Unsupported(message))=>Err(format!("unsupported: malformed assertion not established: {message}")),_=>Err("expected malformed rejection".to_owned())},
                D::AssertUnlinkable{..}=>{let slot=slot.ok_or("unlinkable module slot missing")?;match module(prepared,slot){Ok(module)=>match state.store.instantiate(module,limits()){Err(Error::Link{module,name,reason})=>Ok(format!("link rejection: {module}.{name}: {reason}")),Err(error)=>Err(format!("expected link rejection: {error}")),Ok(_)=>Err("expected link rejection".to_owned())},Err(error)=>Err(error)}},
                D::AssertException{exec,..}=>match execute(exec,&state.instances,&mut state.store,state.current,&state.names){Err(error@ExecutionFailure::Engine(Error::Exception{..}))=>Ok(error.to_string()),Err(error)=>Err(format!("expected exception: {error}")),Ok(actual)=>Err(format!("expected exception; actual {actual:?}"))},
                _=>Err("unsupported: WAST directive outside current runner support".to_owned()),
            }
    }
    pub fn file(path: &Path) -> Result<(usize, usize, usize), Box<dyn StdError + Send + Sync>> {
        let text = std::fs::read_to_string(path)?;
        let mut lexer = wast::lexer::Lexer::new(&text);
        lexer.allow_confusing_unicode(true);
        let buffer = wast::parser::ParseBuffer::new_with_lexer(lexer)?;
        let mut wast = wast::parser::parse::<Wast<'_>>(&buffer)?;
        let hosts = hosts()?;
        let mut prepared = Vec::new();
        let mut slots = vec![None; wast.directives.len()];
        for (index, directive) in wast.directives.iter_mut().enumerate() {
            let encoded = match directive {
                D::Module(module)
                | D::ModuleDefinition(module)
                | D::AssertInvalid { module, .. }
                | D::AssertMalformed { module, .. } => Some(module.encode()),
                D::AssertUnlinkable { module, .. } => Some(module.encode()),
                D::AssertTrap {
                    exec: E::Wat(module),
                    ..
                } => Some(module.encode()),
                _ => None,
            };
            if let Some(bytes) = encoded {
                slots[index] = Some(prepared.len());
                prepared.push(prepare(bytes));
            }
        }
        let mut store = Store::new(resources())?;
        install_spectest(&mut store, &hosts)?;
        let mut state = DirectiveState {
            store,
            instances: Vec::new(),
            names: BTreeMap::new(),
            definitions: BTreeMap::new(),
            registrations: BTreeMap::new(),
            current: None,
            last_definition: None,
        };
        let mut passed = 0;
        let mut failed = 0;
        let mut unsupported = 0;
        for (index, directive) in wast.directives.iter().enumerate() {
            let line = directive.span().linecol_in(&text).0 + 1;
            let outcome = execute_directive(directive, slots[index], &prepared, &mut state);
            match outcome {
                Ok(detail) => {
                    passed += 1;
                    record(index, line, "passed", &detail);
                }
                Err(detail) if detail.contains("unsupported:") => {
                    unsupported += 1;
                    record(index, line, "unsupported", &detail);
                }
                Err(detail) => {
                    failed += 1;
                    record(index, line, "failed", &detail);
                }
            }
        }
        println!(
            "{}",
            json!({"kind":"wast_file","path":path,"passed":passed,"failed":failed,"unsupported":unsupported,"full_complete":failed==0&&unsupported==0,"evidence":"direct execution results; no instruction event stream","profile":{"fuel":limits().fuel,"max_call_depth":limits().max_call_depth,"max_memory_bytes":resources().max_memory_bytes,"max_memories":resources().max_memories,"max_tables":resources().max_tables,"max_table_elements":resources().max_table_elements,"max_gc_objects":resources().max_gc_objects,"max_gc_values":resources().max_gc_values},"registrations":state.registrations.len()})
        );
        Ok((passed, failed, unsupported))
    }
    pub fn run() -> Result<(), Box<dyn StdError + Send + Sync>> {
        let paths = std::env::args().skip(1).collect::<Vec<_>>();
        if paths.is_empty() {
            return Err("usage: conformance <file.wast>...".into());
        }
        let mut passed = 0;
        let mut failed = 0;
        let mut unsupported = 0;
        for path in paths {
            match file(Path::new(&path)) {
                Ok((p, f, u)) => {
                    passed += p;
                    failed += f;
                    unsupported += u;
                }
                Err(error) => {
                    failed += 1;
                    println!(
                        "{}",
                        json!({"kind":"wast_file","path":path,"status":"failed","detail":error.to_string(),"full_complete":false})
                    );
                }
            }
        }
        println!(
            "{}",
            json!({"kind":"wast_summary","passed":passed,"failed":failed,"unsupported":unsupported,"full_complete":failed==0&&unsupported==0})
        );
        if failed != 0 || unsupported != 0 {
            return Err("WAST conformance incomplete".into());
        }
        Ok(())
    }
}
fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let worker = std::thread::Builder::new()
        .name("wast-conformance".to_owned())
        .stack_size(64 * 1024 * 1024)
        .spawn(runner::run)?;
    worker
        .join()
        .map_err(|_| std::io::Error::other("WAST conformance worker terminated unexpectedly"))?
}

/*!
独立场景逐步验证 Store 共享身份与失败副作用，输出实际结果而非只输出测试计数。
*/
mod runner {
    use ngwi_interpreter::{
        ExternAddress, InstanceId, InstanceLimits, InterpreterError as Error, Limits, Module,
        Store, Value,
    };
    #[cfg(feature = "native-jit")]
    use ngwi_native as _;
    use serde_json::{json, Value as Json};
    use std::collections::BTreeMap;
    use std::error::Error as StdError;
    use {ngwi_logger as _, thiserror as _, wasmparser as _, wast as _};

    fn text<'a>(value: &'a Json, key: &str) -> Result<&'a str, Box<dyn StdError>> {
        value
            .get(key)
            .and_then(Json::as_str)
            .ok_or_else(|| format!("missing string: {key}").into())
    }
    fn limits(step: &Json) -> Result<Limits, Box<dyn StdError>> {
        let mut limits = Limits {
            fuel: 1_000_000,
            max_call_depth: 512,
            max_stack_values: 100_000,
        };
        if let Some(values) = step.get("limits") {
            if let Some(value) = values.get("fuel").and_then(Json::as_u64) {
                limits.fuel = value;
            }
            if let Some(value) = values.get("max_call_depth").and_then(Json::as_u64) {
                limits.max_call_depth = usize::try_from(value)?;
            }
            if let Some(value) = values.get("max_stack_values").and_then(Json::as_u64) {
                limits.max_stack_values = usize::try_from(value)?;
            }
        }
        Ok(limits)
    }
    fn value(value: &Json) -> Result<Value, Box<dyn StdError>> {
        if let Some(v) = value.get("i32").and_then(Json::as_i64) {
            return Ok(Value::I32(i32::try_from(v)?));
        }
        if let Some(v) = value.get("i64").and_then(Json::as_i64) {
            return Ok(Value::I64(v));
        }
        Err("unsupported scenario value".into())
    }
    fn result(values: &[Value]) -> Json {
        Json::Array(
            values
                .iter()
                .map(|value| match value {
                    Value::I32(value) => json!({"i32": value}),
                    Value::I64(value) => json!({"i64": value}),
                    value => json!({"other": format!("{value:?}")}),
                })
                .collect(),
        )
    }
    fn failure(error: &Error) -> Json {
        match error {
            Error::Trap { kind, .. } | Error::Instantiation(kind) => {
                json!({"trap": format!("{kind:?}")})
            }
            Error::Link { .. } => json!({"error": "link_error"}),
            Error::Exception { .. } => json!({"error": "uncaught_exception"}),
            Error::ForeignStore => json!({"error": "foreign_store"}),
            Error::Resource("fuel") => json!({"error": "fuel"}),
            error => json!({"error": format!("{error:?}")}),
        }
    }
    fn instance<'a>(
        name: &str,
        instances: &'a BTreeMap<String, (String, InstanceId)>,
    ) -> Result<&'a (String, InstanceId), Box<dyn StdError>> {
        instances
            .get(name)
            .ok_or_else(|| format!("instance not found: {name}").into())
    }
    fn export(
        reference: &Json,
        stores: &BTreeMap<String, Store<'_>>,
        instances: &BTreeMap<String, (String, InstanceId)>,
    ) -> Result<ExternAddress, Box<dyn StdError>> {
        let (store, id) = instance(text(reference, "instance")?, instances)?;
        Ok(stores
            .get(store)
            .ok_or("Store not found")?
            .export(*id, text(reference, "export")?)?)
    }
    fn wasm_path(
        output: &std::path::Path,
        case: &Json,
        definition: &Json,
    ) -> Result<std::path::PathBuf, Box<dyn StdError>> {
        Ok(output.join(format!(
            "{}--{}.wasm",
            text(case, "id")?,
            text(definition, "id")?
        )))
    }
    fn unknown_operation(op: &str) -> Box<dyn StdError> {
        format!("unknown operation: {op}").into()
    }
    fn scenario(
        case: &Json,
        output: Option<&std::path::Path>,
    ) -> Result<(usize, usize), Box<dyn StdError>> {
        let definitions = case
            .get("modules")
            .and_then(Json::as_array)
            .ok_or("missing modules")?;
        let mut modules = BTreeMap::new();
        for definition in definitions {
            let bytes = wat::parse_str(text(definition, "wat")?)?;
            if let Some(output) = output {
                std::fs::write(wasm_path(output, case, definition)?, &bytes)?;
            }
            modules.insert(text(definition, "id")?.to_owned(), Module::load(&bytes)?);
        }
        let mut stores = BTreeMap::new();
        stores.insert("default".to_owned(), Store::new(InstanceLimits::default())?);
        let mut instances = BTreeMap::new();
        let mut passed = 0;
        let mut failed = 0;
        for (index, step) in case
            .get("steps")
            .and_then(Json::as_array)
            .ok_or("missing steps")?
            .iter()
            .enumerate()
        {
            let name = step
                .get("store")
                .and_then(Json::as_str)
                .unwrap_or("default");
            let actual = match text(step, "op")? {
                "create_store" => {
                    stores.insert(name.to_owned(), Store::new(InstanceLimits::default())?);
                    json!({})
                }
                "instantiate" | "instantiate_with_externals" => {
                    let imports = step
                        .get("imports")
                        .and_then(Json::as_array)
                        .map(|references| {
                            references
                                .iter()
                                .map(|reference| export(reference, &stores, &instances))
                                .collect::<Result<Vec<_>, _>>()
                        })
                        .transpose()?;
                    let store = stores.get_mut(name).ok_or("Store not found")?;
                    let module = modules
                        .get(text(step, "module")?)
                        .ok_or("Module not found")?;
                    let outcome = if let Some(imports) = imports {
                        store.instantiate_with_externals(module, &imports, limits(step)?)
                    } else {
                        store.instantiate(module, limits(step)?)
                    };
                    match outcome {
                        Ok(id) => {
                            instances
                                .insert(text(step, "instance")?.to_owned(), (name.to_owned(), id));
                            json!({})
                        }
                        Err(error) => failure(&error),
                    }
                }
                "register" => {
                    let (store, id) = instance(text(step, "instance")?, &instances)?;
                    match stores
                        .get_mut(store)
                        .ok_or("Store not found")?
                        .register(text(step, "name")?, *id)
                    {
                        Ok(()) => json!({}),
                        Err(error) => failure(&error),
                    }
                }
                "invoke" => {
                    let args = step
                        .get("args")
                        .and_then(Json::as_array)
                        .ok_or("missing args")?
                        .iter()
                        .map(value)
                        .collect::<Result<Vec<_>, _>>()?;
                    let (store, id) = instance(text(step, "instance")?, &instances)?;
                    match stores.get_mut(store).ok_or("Store not found")?.invoke(
                        *id,
                        text(step, "export")?,
                        &args,
                        limits(step)?,
                    ) {
                        Ok(values) => json!({"values": result(&values)}),
                        Err(error) => failure(&error),
                    }
                }
                "compare_exports_identity" => {
                    json!({"same": export(step.get("left").ok_or("missing left")?, &stores, &instances)? == export(step.get("right").ok_or("missing right")?, &stores, &instances)?})
                }
                op => return Err(unknown_operation(op)),
            };
            let expected = step.get("expect").cloned().unwrap_or_else(|| {
                if text(step, "op").ok() == Some("invoke") {
                    json!({"values": []})
                } else {
                    json!({})
                }
            });
            let success = actual == expected;
            if success {
                passed += 1;
            } else {
                failed += 1;
            }
            println!(
                "{}",
                json!({"kind": "store_step", "case": text(case, "id")?, "index": index, "step": step, "actual": actual, "expected": expected, "passed": success})
            );
        }
        Ok((passed, failed))
    }
    pub fn run() -> Result<(), Box<dyn StdError>> {
        let path = std::env::args()
            .nth(1)
            .ok_or("usage: linking <cases.json>")?;
        let output = std::env::args().nth(2).map(std::path::PathBuf::from);
        if let Some(output) = &output {
            std::fs::create_dir_all(output)?;
        }
        let input: Json = serde_json::from_str(&std::fs::read_to_string(path)?)?;
        let cases = input
            .get("cases")
            .and_then(Json::as_array)
            .ok_or("missing cases")?;
        let mut passed = 0;
        let mut failed = 0;
        for case in cases {
            match scenario(case, output.as_deref()) {
                Ok((p, f)) => {
                    passed += p;
                    failed += f;
                }
                Err(error) => {
                    failed += 1;
                    println!(
                        "{}",
                        json!({"kind": "store_harness_error", "case": case.get("id"), "error": error.to_string()})
                    );
                }
            }
        }
        println!(
            "{}",
            json!({"kind": "store_summary", "cases": cases.len(), "passed": passed, "failed": failed})
        );
        if failed != 0 {
            return Err("Store scenario failures".into());
        }
        Ok(())
    }
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    runner::run()
}

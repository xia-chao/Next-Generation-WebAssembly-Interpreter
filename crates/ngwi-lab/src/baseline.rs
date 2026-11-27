/*!
Wasmi 参考引擎适配；显式验证、eager 翻译和计量执行，避免默认策略漂移。
*/
use crate::{
    consts::{MAX_MEMORY_BYTES, MAX_TABLE_ELEMENTS},
    types::{Prepared, Session},
    LabError, Outcome, Request,
};
use std::time::Instant;
use wasmi::{
    CompilationMode, Config, Engine, Linker, Module, Store, StoreLimitsBuilder, Val, ValType,
};

impl Prepared {
    pub(crate) fn new(wasm: &[u8]) -> Result<Self, LabError> {
        let mut config = Config::default();
        config
            .compilation_mode(CompilationMode::Eager)
            .consume_fuel(true)
            .floats(false)
            .wasm_sign_extension(false)
            .wasm_saturating_float_to_int(false)
            .wasm_multi_value(false)
            .wasm_multi_memory(false)
            .wasm_bulk_memory(false)
            .wasm_reference_types(false)
            .wasm_tail_call(false)
            .wasm_extended_const(false)
            .wasm_custom_page_sizes(false)
            .wasm_wide_arithmetic(false);
        let engine = Engine::new(&config);
        let module = Module::new(&engine, wasm).map_err(LabError::Prepare)?;
        Ok(Self { engine, module })
    }

    pub(crate) fn instantiate(&self, request: &Request) -> Result<Session, LabError> {
        let limits = StoreLimitsBuilder::new()
            .memory_size(MAX_MEMORY_BYTES)
            .table_elements(MAX_TABLE_ELEMENTS)
            .instances(1)
            .memories(1)
            .tables(1)
            .build();
        let mut store = Store::new(&self.engine, limits);
        store.limiter(|limits| limits);
        store.set_fuel(request.fuel).map_err(LabError::Fuel)?;
        let linker = Linker::new(&self.engine);
        let instance = linker
            .instantiate_and_start(&mut store, &self.module)
            .map_err(LabError::Instantiate)?;
        let function = instance
            .get_func(&store, &request.entry)
            .ok_or_else(|| LabError::MissingEntry(request.entry.to_owned()))?;
        let ty = function.ty(&store);
        if ty.results() != [ValType::I32]
            || ty.params().len() != request.args.len()
            || ty.params().iter().any(|ty| *ty != ValType::I32)
        {
            return Err(LabError::Signature);
        }
        /*
        start 函数与入口各有独立预算；实例化不影响入口可用 fuel。
        */
        store.set_fuel(request.fuel).map_err(LabError::Fuel)?;
        Ok(Session {
            store,
            function,
            params: request.args.iter().copied().map(Val::I32).collect(),
        })
    }

    pub(crate) fn invoke(session: &mut Session) -> Result<(Outcome, u128), LabError> {
        let mut outputs = [Val::I32(0)];
        let begin = Instant::now();
        let result = session
            .function
            .call(&mut session.store, &session.params, &mut outputs);
        let execute_ns = begin.elapsed().as_nanos();
        let outcome = match result {
            Ok(()) => match outputs.first().and_then(Val::i32) {
                Some(value) => Outcome::Returned { value },
                None => Outcome::Trapped {
                    code: "unexpected_result_type".to_owned(),
                    message: "entry returned a value outside the validated signature".to_owned(),
                },
            },
            Err(error) => Outcome::Trapped {
                code: error
                    .as_trap_code()
                    .map_or_else(|| "engine_error".to_owned(), |code| format!("{code:?}")),
                message: error.to_string(),
            },
        };
        Ok((outcome, execute_ns))
    }
}

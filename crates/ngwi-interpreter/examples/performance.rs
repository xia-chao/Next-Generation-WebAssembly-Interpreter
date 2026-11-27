/*!
正式实验入口分开记录加载、实例化与执行；实现探针必须移除后才允许采样。
*/
mod runner {
    use ngwi_interpreter::{Instance, Limits, Module, Value};
    use ngwi_logger::{Level, Stage, Trace};
    #[cfg(feature = "native-jit")]
    use ngwi_native as _;
    use serde_json::json;
    use std::{error::Error, hint::black_box, time::Instant};
    use {thiserror as _, wasmparser as _, wast as _};

    fn batch(
        instance: &mut Instance<'_>,
        arguments: &[Value],
        expected: i32,
        iterations: u64,
        limits: Limits,
        exports: (&str, &str),
    ) -> Result<u64, Box<dyn Error>> {
        let start = Instant::now();
        for index in 0..iterations {
            let name = if index % 2 == 0 { exports.0 } else { exports.1 };
            let result = black_box(instance.invoke(name, black_box(arguments), limits)?);
            if result.as_slice() != [Value::I32(expected)] {
                return Err("unexpected benchmark result".into());
            }
        }
        Ok(u64::try_from(start.elapsed().as_nanos())?)
    }
    pub fn run() -> Result<(), Box<dyn Error>> {
        let arguments = std::env::args().skip(1).collect::<Vec<_>>();
        let [input, argument, expected, iterations, log, extra @ ..] = arguments.as_slice() else {
            return Err(
                "usage: performance <wat-or-wasm> <i32-arg> <i32-result> <iterations> <jsonl> [alternate-export]"
                    .into(),
            );
        };
        let alternate = match extra {
            [] => "run",
            [name] => name.as_str(),
            _ => return Err("expected at most one alternate export name".into()),
        };
        let argument = argument.parse::<i32>()?;
        let expected = expected.parse::<i32>()?;
        let iterations = iterations.parse::<u64>()?;
        if iterations == 0 {
            return Err("iterations must be positive".into());
        }
        let source = std::fs::read(input)?;
        let wasm = wat::parse_bytes(&source)?;
        let mut trace = Trace::to_jsonl(log)?;
        let start = Instant::now();
        let module = Module::load(&wasm)?;
        let load_ns = u64::try_from(start.elapsed().as_nanos())?;
        trace.record(
            Level::Info,
            Stage::Validation,
            input,
            "module loaded",
            json!({"elapsed_ns": load_ns, "module_bytes": wasm.len()}),
        )?;
        let limits = Limits {
            fuel: 10_000_000,
            max_call_depth: 64,
            max_stack_values: 10_000,
        };
        let start = Instant::now();
        let mut instance = module.instantiate(limits)?;
        let instantiate_ns = u64::try_from(start.elapsed().as_nanos())?;
        trace.record(
            Level::Info,
            Stage::Instantiation,
            input,
            "instance created",
            json!({"elapsed_ns": instantiate_ns, "max_memory_bytes": 32 * 1024 * 1024}),
        )?;
        let values = [Value::I32(argument)];
        let warmup = 1000;
        let warmup_ns = batch(
            &mut instance,
            &values,
            expected,
            warmup,
            limits,
            ("run", alternate),
        )?;
        trace.record(
            Level::Info,
            Stage::Benchmark,
            input,
            "warmup complete",
            json!({"iterations": warmup, "elapsed_ns": warmup_ns}),
        )?;
        let elapsed_ns = batch(
            &mut instance,
            &values,
            expected,
            iterations,
            limits,
            ("run", alternate),
        )?;
        trace.record(Level::Info, Stage::Benchmark, input, "execution batch complete", json!({"iterations": iterations, "elapsed_ns": elapsed_ns, "argument": argument, "expected_result": expected, "fuel_per_invocation": limits.fuel, "max_call_depth": limits.max_call_depth, "max_stack_values": limits.max_stack_values, "instrumentation": "none", "profile": "release", "exports": ["run", alternate]}))?;
        trace.finish()?;
        Ok(())
    }
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    runner::run()
}

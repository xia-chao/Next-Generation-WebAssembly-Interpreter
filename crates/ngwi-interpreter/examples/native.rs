/*!
分开计量原生编译、首次执行、完整调用生命周期与暖执行；输出写入位于计时范围外。
*/
mod experiment {
    use ngwi_interpreter::{Instance, Limits, Module, NativeFunction, Value};
    use ngwi_logger::{Level, Stage, Trace};
    use ngwi_native as _;
    use serde_json::{json, Value as Json};
    use std::{error::Error, hint::black_box, time::Instant};
    use {thiserror as _, wasmparser as _, wast as _};

    fn elapsed(start: Instant) -> Result<u64, Box<dyn Error>> {
        Ok(u64::try_from(start.elapsed().as_nanos())?)
    }
    fn invoke(
        instance: &mut Instance<'_>,
        native: Option<&NativeFunction>,
        args: &[Value],
        limits: Limits,
        expected: &[Value],
    ) -> Result<(), Box<dyn Error>> {
        let actual = match native {
            Some(native) => native.invoke(black_box(args), limits)?,
            None => instance.invoke("run", black_box(args), limits)?,
        };
        if black_box(actual).as_slice() != expected {
            return Err("benchmark result mismatch".into());
        }
        Ok(())
    }
    pub fn run() -> Result<(), Box<dyn Error>> {
        let cli = std::env::args().skip(1).collect::<Vec<_>>();
        let [mode, request, iterations, log] = cli.as_slice() else {
            return Err(
                "usage: native <interpret|native> <request.json> <iterations> <log.jsonl>".into(),
            );
        };
        if !matches!(mode.as_str(), "interpret" | "native") {
            return Err("unknown mode".into());
        }
        let iterations = iterations.parse::<u64>()?;
        if iterations == 0 {
            return Err("iterations must be positive".into());
        }
        let request: Json = serde_json::from_slice(&std::fs::read(request)?)?;
        let input = request["path"].as_str().ok_or("missing path")?;
        let args = request["args"]
            .as_array()
            .ok_or("missing arguments")?
            .iter()
            .map(|v| Ok(Value::I32(i32::try_from(v.as_i64().ok_or("argument")?)?)))
            .collect::<Result<Vec<_>, Box<dyn Error>>>()?;
        let expected = request["expected"]
            .as_array()
            .ok_or("missing expected result")?
            .iter()
            .map(|v| {
                Ok(Value::I32(i32::try_from(
                    v.as_i64().ok_or("expected value")?,
                )?))
            })
            .collect::<Result<Vec<_>, Box<dyn Error>>>()?;
        let limits = Limits {
            fuel: 100_000_000,
            max_call_depth: 64,
            max_stack_values: 10_000,
        };
        let source = std::fs::read(input)?;
        let wasm = wat::parse_bytes(&source)?;
        let mut trace = Trace::to_jsonl(log)?;
        let lifetime = Instant::now();
        let begin = Instant::now();
        let module = Module::load(&wasm)?;
        let load_ns = elapsed(begin)?;
        let begin = Instant::now();
        let mut instance = module.instantiate(limits)?;
        let instantiate_ns = elapsed(begin)?;
        let begin = Instant::now();
        let mut native = if mode == "native" {
            Some(
                module
                    .compile_native("run", 262144)?
                    .ok_or("native function ineligible")?,
            )
        } else {
            None
        };
        let compile_ns = if native.is_some() { elapsed(begin)? } else { 0 };
        let code_bytes = native.as_ref().map(NativeFunction::code_bytes).unwrap_or(0);
        let mapped_bytes = native
            .as_ref()
            .map(NativeFunction::mapped_bytes)
            .unwrap_or(0);
        let begin = Instant::now();
        invoke(&mut instance, native.as_ref(), &args, limits, &expected)?;
        let first_ns = elapsed(begin)?;
        let cold_ns = elapsed(lifetime)?;
        for _ in 1..iterations {
            invoke(&mut instance, native.as_ref(), &args, limits, &expected)?;
        }
        let begin = Instant::now();
        if let Some(code) = native.take() {
            code.close()?;
        }
        drop(instance);
        let release_ns = elapsed(begin)?;
        let lifetime_ns = elapsed(lifetime)?;
        let mut instance = module.instantiate(limits)?;
        let native = if mode == "native" {
            Some(
                module
                    .compile_native("run", 262144)?
                    .ok_or("warm native function ineligible")?,
            )
        } else {
            None
        };
        for _ in 0..100 {
            invoke(&mut instance, native.as_ref(), &args, limits, &expected)?;
        }
        let begin = Instant::now();
        for _ in 0..iterations {
            invoke(&mut instance, native.as_ref(), &args, limits, &expected)?;
        }
        let warm_ns = elapsed(begin)?;
        trace.record(Level::Info, Stage::Benchmark, input, "explicit execution tier measured",
            json!({"mode":mode,"iterations":iterations,"warmup":100,"load_ns":load_ns,
                "instantiate_ns":instantiate_ns,"compile_ns":compile_ns,"first_ns":first_ns,
                "cold_ns":cold_ns,"lifetime_ns":lifetime_ns,"warm_ns":warm_ns,"release_ns":release_ns,
                "code_bytes":code_bytes,"mapped_bytes":mapped_bytes,
                "actual":request["expected"],"instrumentation":"none","fuel":limits.fuel,
                "register_feature":cfg!(feature="register-interpreter"),
                "lifetime_boundary":"module load through specified calls and code/instance release; input IO, module drop and process launch excluded"}))?;
        if let Some(native) = native {
            native.close()?;
        }
        trace.finish()?;
        Ok(())
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    experiment::run()
}

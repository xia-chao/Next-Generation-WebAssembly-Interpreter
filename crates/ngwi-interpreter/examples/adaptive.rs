/*!
比较显式固定阈值分层与同配置解释执行；只记录计时完成后的结果和选层快照。
*/
mod experiment {
    use ngwi_interpreter::{AdaptiveInstance, Instance, Limits, Module, TierPolicy, Value};
    use ngwi_logger::{Level, Stage, Trace};
    use ngwi_native as _;
    use serde_json::{json, Value as Json};
    use std::{error::Error, hint::black_box, time::Instant};
    use {thiserror as _, wasmparser as _, wast as _};

    enum Runner<'module> {
        Interpreter(Instance<'module>),
        Adaptive(AdaptiveInstance<'module>),
    }
    impl<'module> Runner<'module> {
        fn new(
            module: &'module Module,
            adaptive: bool,
            limits: Limits,
            threshold: u64,
        ) -> Result<Self, Box<dyn Error>> {
            Ok(if adaptive {
                Self::Adaptive(module.instantiate_adaptive(
                    limits,
                    TierPolicy {
                        successful_calls_before_compile: threshold,
                        max_compile_attempts: 1,
                        max_function_code_bytes: 262144,
                        max_resident_mapped_bytes: 262144,
                    },
                )?)
            } else {
                Self::Interpreter(module.instantiate(limits)?)
            })
        }
        fn invoke(
            &mut self,
            args: &[Value],
            expected: &[Value],
            limits: Limits,
        ) -> Result<(), Box<dyn Error>> {
            let actual = match self {
                Self::Interpreter(instance) => instance.invoke("run", black_box(args), limits)?,
                Self::Adaptive(instance) => instance.invoke("run", black_box(args), limits)?,
            };
            if black_box(actual).as_slice() != expected {
                return Err("benchmark result mismatch".into());
            }
            Ok(())
        }
        fn snapshot(&self) -> Json {
            match self {
                Self::Interpreter(_) => Json::Null,
                Self::Adaptive(instance) => {
                    let state = instance.snapshot();
                    json!({"compile_attempts":state.compile_attempts,"interpreted_calls":state.interpreted_calls,
                        "native_calls":state.native_calls,"mapped_bytes":state.resident_mapped_bytes,"code_bytes":state.resident_code_bytes})
                }
            }
        }
        fn close(self) -> Result<(), Box<dyn Error>> {
            match self {
                Self::Adaptive(instance) => instance.close()?,
                Self::Interpreter(instance) => drop(instance),
            }
            Ok(())
        }
    }
    fn elapsed(begin: Instant) -> Result<u64, Box<dyn Error>> {
        Ok(u64::try_from(begin.elapsed().as_nanos())?)
    }
    pub fn run() -> Result<(), Box<dyn Error>> {
        let cli = std::env::args().skip(1).collect::<Vec<_>>();
        let [mode, request, count, threshold, log] = cli.as_slice() else {
            return Err("usage: adaptive <interpret|adaptive> <request.json> <iterations> <success_threshold> <log.jsonl>".into());
        };
        if !matches!(mode.as_str(), "interpret" | "adaptive") {
            return Err("unknown mode".into());
        }
        let count = count.parse::<u64>()?;
        let threshold = threshold.parse::<u64>()?;
        if count == 0 || threshold == 0 {
            return Err("count and threshold must be positive".into());
        }
        let request: Json = serde_json::from_slice(&std::fs::read(request)?)?;
        let input = request["path"].as_str().ok_or("path")?;
        let values = |name: &str| -> Result<Vec<Value>, Box<dyn Error>> {
            request[name]
                .as_array()
                .ok_or("values")?
                .iter()
                .map(|value| {
                    Ok(Value::I32(i32::try_from(
                        value.as_i64().ok_or("i32 value")?,
                    )?))
                })
                .collect()
        };
        let args = values("args")?;
        let expected = values("expected")?;
        let source = std::fs::read(input)?;
        let wasm = wat::parse_bytes(&source)?;
        let limits = Limits {
            fuel: 100_000_000,
            max_call_depth: 64,
            max_stack_values: 10000,
        };
        let mut trace = Trace::to_jsonl(log)?;
        let lifetime = Instant::now();
        let module = Module::load(&wasm)?;
        let mut runner = Runner::new(&module, mode == "adaptive", limits, threshold)?;
        runner.invoke(&args, &expected, limits)?;
        let cold_ns = elapsed(lifetime)?;
        for _ in 1..count {
            runner.invoke(&args, &expected, limits)?;
        }
        let snapshot = runner.snapshot();
        let begin = Instant::now();
        runner.close()?;
        let release_ns = elapsed(begin)?;
        let lifetime_ns = elapsed(lifetime)?;
        let mut runner = Runner::new(&module, mode == "adaptive", limits, threshold)?;
        for _ in 0..100 {
            runner.invoke(&args, &expected, limits)?;
        }
        let begin = Instant::now();
        for _ in 0..count {
            runner.invoke(&args, &expected, limits)?;
        }
        let warm_ns = elapsed(begin)?;
        let warm_snapshot = runner.snapshot();
        runner.close()?;
        trace.record(Level::Info, Stage::Benchmark, input, "fixed threshold tier measured", json!({
            "mode":mode,"iterations":count,"threshold":threshold,"warmup":100,"cold_ns":cold_ns,
            "lifetime_ns":lifetime_ns,"release_ns":release_ns,"warm_ns":warm_ns,"snapshot":snapshot,
            "warm_snapshot":warm_snapshot,"actual":request["expected"],"fuel":limits.fuel,
            "instrumentation":"none","register_feature":cfg!(feature="register-interpreter"),
            "lifetime_boundary":"module load through specified calls and code/instance release; input IO, module drop and process launch excluded"
        }))?;
        trace.finish()?;
        Ok(())
    }
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    experiment::run()
}

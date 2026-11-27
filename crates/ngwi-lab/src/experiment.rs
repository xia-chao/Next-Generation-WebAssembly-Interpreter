/*!
保留 cold 与 warm 原始采样；返回功能结果。
*/
pub mod sampling {
    use crate::{
        consts::{ENGINE_SOURCE, ENGINE_VERSION, MAX_MEMORY_BYTES},
        types::Prepared,
        LabError, Outcome, Report, Request, Sample,
    };
    use sha2::{Digest, Sha256};
    use std::time::Instant;

    fn cold(wasm: &[u8], request: &Request) -> Result<Sample, LabError> {
        let begin = Instant::now();
        let prepared = Prepared::new(wasm)?;
        let prepare_ns = begin.elapsed().as_nanos();
        let instantiate = Instant::now();
        let mut session = prepared.instantiate(request)?;
        let instantiate_ns = instantiate.elapsed().as_nanos();
        let (outcome, execute_ns) = Prepared::invoke(&mut session)?;
        Ok(Sample {
            mode: "cold",
            elapsed_ns: begin.elapsed().as_nanos(),
            prepare_ns: Some(prepare_ns),
            instantiate_ns,
            execute_ns,
            outcome,
        })
    }

    fn warm(prepared: &Prepared, request: &Request) -> Result<Sample, LabError> {
        let begin = Instant::now();
        let instantiate = Instant::now();
        let mut session = prepared.instantiate(request)?;
        let instantiate_ns = instantiate.elapsed().as_nanos();
        let (outcome, execute_ns) = Prepared::invoke(&mut session)?;
        Ok(Sample {
            mode: "warm",
            elapsed_ns: begin.elapsed().as_nanos(),
            prepare_ns: None,
            instantiate_ns,
            execute_ns,
            outcome,
        })
    }

    fn report(wasm: &[u8], request: Request, warmup: u32, samples: Vec<Sample>) -> Report {
        Report {
            schema_version: 2,
            observation_mode: "result_only",
            engine: "wasmi",
            engine_version: ENGINE_VERSION,
            engine_source: ENGINE_SOURCE,
            compilation: "eager",
            dispatch: "portable",
            feature_scope: "integer_mvp_with_mutable_globals_no_host_imports_i32_entry",
            build_profile: if cfg!(debug_assertions) {
                "debug"
            } else {
                "release"
            },
            architecture: std::env::consts::ARCH,
            os: std::env::consts::OS,
            wasm_sha256: format!("{:x}", Sha256::digest(wasm)),
            wasm_bytes: wasm.len(),
            entry: request.entry,
            args: request.args,
            fuel_per_invocation: request.fuel,
            max_memory_bytes: MAX_MEMORY_BYTES,
            warmup,
            samples,
            unmeasured: [
                "peak_rss",
                "representation_bytes",
                "translation_temporary_bytes",
                "dispatch_count",
                "hardware_counters",
            ],
        }
    }

    pub fn execute(wasm: &[u8], request: Request) -> Result<Report, LabError> {
        if request.fuel == 0 {
            return Err(LabError::Configuration);
        }
        let sample = cold(wasm, &request)?;
        Ok(report(wasm, request, 0, vec![sample]))
    }

    pub fn benchmark(
        wasm: &[u8],
        request: Request,
        count: u32,
        warmup: u32,
    ) -> Result<Report, LabError> {
        if request.fuel == 0 || count == 0 || count > 10_000 || warmup > 10_000 {
            return Err(LabError::Configuration);
        }
        let prepared = Prepared::new(wasm)?;
        for _ in 0..warmup {
            let sample = warm(&prepared, &request)?;
            if !matches!(sample.outcome, Outcome::Returned { .. }) {
                return Err(LabError::Warmup(sample.outcome));
            }
        }
        let mut samples = Vec::new();
        for _ in 0..count {
            samples.push(cold(wasm, &request)?);
            samples.push(warm(&prepared, &request)?);
        }
        Ok(report(wasm, request, warmup, samples))
    }
}

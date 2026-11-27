/*!
实验输入、执行状态与可序列化证据的词汇；耗时以原始纳秒样本保留。
*/
use serde::Serialize;
use wasmi::{Engine, Func, Module, Store, StoreLimits, Val};

#[derive(Debug)]
pub struct Request {
    pub entry: String,
    pub args: Vec<i32>,
    pub fuel: u64,
}

#[derive(Debug, Serialize, PartialEq)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum Outcome {
    Returned { value: i32 },
    Trapped { code: String, message: String },
}

#[derive(Debug, Serialize)]
pub struct Sample {
    pub mode: &'static str,
    pub elapsed_ns: u128,
    pub prepare_ns: Option<u128>,
    pub instantiate_ns: u128,
    pub execute_ns: u128,
    pub outcome: Outcome,
}

#[derive(Debug, Serialize)]
pub struct Report {
    pub schema_version: u32,
    pub observation_mode: &'static str,
    pub engine: &'static str,
    pub engine_version: &'static str,
    pub engine_source: &'static str,
    pub compilation: &'static str,
    pub dispatch: &'static str,
    pub feature_scope: &'static str,
    pub build_profile: &'static str,
    pub architecture: &'static str,
    pub os: &'static str,
    pub wasm_sha256: String,
    pub wasm_bytes: usize,
    pub entry: String,
    pub args: Vec<i32>,
    pub fuel_per_invocation: u64,
    pub max_memory_bytes: usize,
    pub warmup: u32,
    pub samples: Vec<Sample>,
    pub unmeasured: [&'static str; 5],
}

pub(crate) struct Prepared {
    pub engine: Engine,
    pub module: Module,
}

pub(crate) struct Session {
    pub store: Store<StoreLimits>,
    pub function: Func,
    pub params: Vec<Val>,
}

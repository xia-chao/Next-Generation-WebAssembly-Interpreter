use serde::Serialize;
use std::io::Write;

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    Debug,
    Info,
    Warn,
    Error,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    Input,
    Validation,
    Translation,
    Instantiation,
    Execution,
    Benchmark,
    Interpreter,
    Reference,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Event {
    pub schema_version: u32,
    pub sequence: u64,
    pub level: Level,
    pub stage: Stage,
    pub subject: String,
    pub message: String,
    pub fields: serde_json::Value,
}

pub struct Trace {
    pub(crate) events: Vec<Event>,
    pub(crate) writer: Option<Box<dyn Write>>,
    pub(crate) next_sequence: u64,
}

/*!
垃圾回收的类型与对象词汇独立于解析库，具体类型身份由模块类型索引表示。
*/
use crate::types::{Value, ValueType};
#[derive(Debug)]
pub struct GcType {
    pub supertype: Option<u32>,
    pub composite: GcComposite,
}
#[derive(Debug)]
pub enum GcComposite {
    Function,
    Struct(Vec<GcField>),
    Array(GcField),
}
#[derive(Debug, Copy, Clone)]
pub struct GcField {
    pub storage: GcStorage,
    pub mutable: bool,
}
#[derive(Debug, Copy, Clone)]
pub enum GcStorage {
    Value(ValueType),
    I8,
    I16,
}
#[derive(Debug, Default)]
pub struct GcHeap {
    pub(crate) objects: Vec<GcObject>,
}
#[derive(Debug)]
pub enum GcObject {
    Struct { ty: u32, fields: Vec<Value> },
    Array { ty: u32, elements: Vec<Value> },
}

/*!
存储域类型身份按完整递归组结构复用，组内相对引用与既有规范身份分别表示。
*/
use crate::{
    gc_types::GcType,
    types::{Signature, ValueType},
};
#[derive(Debug, Default)]
pub(crate) struct TypeRegistry {
    pub(crate) types: Vec<GcType>,
    pub(crate) signatures: Vec<Option<Signature>>,
    pub(crate) groups: Vec<RegisteredGroup>,
}
#[derive(Debug)]
pub(crate) struct RegisteredGroup {
    pub key: Vec<MemberKey>,
    pub indices: Vec<u32>,
}
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum TypeIndex {
    Relative(u32),
    Canonical(u32),
}
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum ValueKey {
    Plain(ValueType),
    Reference { nullable: bool, index: TypeIndex },
}
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum StorageKey {
    Value(ValueKey),
    I8,
    I16,
}
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct FieldKey {
    pub storage: StorageKey,
    pub mutable: bool,
}
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum CompositeKey {
    Function {
        params: Vec<ValueKey>,
        results: Vec<ValueKey>,
    },
    Struct(Vec<FieldKey>),
    Array(FieldKey),
}
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct MemberKey {
    pub final_: bool,
    pub supertype: Option<TypeIndex>,
    pub composite: CompositeKey,
}

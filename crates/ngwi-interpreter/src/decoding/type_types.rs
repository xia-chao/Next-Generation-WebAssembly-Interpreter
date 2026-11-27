/*!
模块类型索引覆盖每个递归组成员；函数签名只在对应成员为函数时存在。
*/
use crate::gc_types::GcType;
use crate::types::Signature;
#[derive(Debug)]
pub(crate) struct TypeDefinitions {
    pub types: Vec<GcType>,
    pub signatures: Vec<Option<Signature>>,
    pub rec_groups: Vec<crate::store_types::RecGroupDefinition>,
}

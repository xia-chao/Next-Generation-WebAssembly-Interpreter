/*!
表声明与存储只承载纯数据，表地址位宽与元素引用类别分别记录。
*/
use crate::reference_types::{ReferenceType, ReferenceValue};
#[derive(Debug, Copy, Clone)]
pub struct TableType {
    pub is64: bool,
    pub minimum: u64,
    pub maximum: Option<u64>,
    pub element: ReferenceType,
}
#[derive(Debug)]
pub struct Table {
    pub(crate) ty: TableType,
    pub(crate) entries: Vec<ReferenceValue>,
    pub(crate) length: u64,
}

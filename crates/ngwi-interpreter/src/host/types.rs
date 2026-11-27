/*!
宿主函数契约仅含显式参数、结果类型和无状态函数指针，不隐式获得实例内存访问权限。
*/
use crate::host_error::HostError;
use crate::types::{Value, ValueType};
use std::collections::BTreeMap;

#[derive(Debug)]
pub struct HostFunction {
    pub params: Vec<ValueType>,
    pub results: Vec<ValueType>,
    pub callback: fn(&[Value]) -> Result<Vec<Value>, HostError>,
}
#[derive(Debug, Default)]
pub struct HostFunctions {
    pub(crate) modules: BTreeMap<String, BTreeMap<String, HostFunction>>,
}

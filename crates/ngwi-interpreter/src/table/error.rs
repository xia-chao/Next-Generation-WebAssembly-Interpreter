/*!
生产表存储只报告规范越界；测试便捷入口额外验证引用类别，不替代实例动态类型检查。
*/
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum TableAccessError {
    OutOfBounds,
    #[cfg(test)]
    TypeMismatch,
}

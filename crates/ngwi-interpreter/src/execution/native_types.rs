/*!
显式原生函数持有不可变代码版本及原函数身份，不持有实例实体或任意机器码入口。
*/
pub struct NativeFunction {
    pub(crate) compiled: ngwi_native::CompiledFunction,
    pub(crate) function: u32,
}

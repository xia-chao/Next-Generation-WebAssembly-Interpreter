/*!
运行时地址同时携带 Store 身份和对象池位置，外部不能构造或跨 Store 混用句柄。
*/
pub(crate) mod addresses {
    #[derive(Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
    pub(crate) struct StoreId(pub(crate) u64);

    macro_rules! address {
        ($name:ident) => {
            #[derive(Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
            pub struct $name {
                pub(crate) store: StoreId,
                pub(crate) index: u32,
            }
        };
    }
    address!(InstanceId);
    address!(FuncAddress);
    address!(MemoryAddress);
    address!(TableAddress);
    address!(GlobalAddress);
    address!(TagAddress);
    address!(GcAddress);
    address!(ExternRefAddress);
    address!(ExceptionAddress);
    address!(TypeId);
}

pub(crate) use addresses::StoreId;
pub use addresses::{
    ExceptionAddress, ExternRefAddress, FuncAddress, GcAddress, GlobalAddress, InstanceId,
    MemoryAddress, TableAddress, TagAddress, TypeId,
};

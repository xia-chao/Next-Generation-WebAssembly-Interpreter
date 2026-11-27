/*!
独立解释器的模块、函数、指令和值词汇；第三方解析类型不进入执行状态。
*/
use crate::{
    floating_types::{FloatBinary, FloatUnary, NumericConversion},
    memory_types::{MemoryLoad, MemoryStore, MemoryType},
};
use crate::{
    gc_types::GcType,
    reference_types::{ReferenceKind, ReferenceType, ReferenceValue},
    simd_types::{SimdInstruction, SimdMemoryOp},
    table_types::TableType,
};
use std::collections::BTreeMap;

#[derive(Debug, Copy, Clone, PartialEq)]
pub enum Value {
    I32(i32),
    I64(i64),
    F32(f32),
    F64(f64),
    V128([u8; 16]),
    Ref(ReferenceValue),
}
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum ValueType {
    I32,
    I64,
    F32,
    F64,
    V128,
    Ref(ReferenceType),
}
#[derive(Debug, Copy, Clone)]
pub struct Limits {
    pub fuel: u64,
    pub max_call_depth: usize,
    pub max_stack_values: usize,
}
#[derive(Debug)]
pub struct Module {
    pub(crate) imports: Vec<crate::store_types::ImportDefinition>,
    pub(crate) rec_groups: Vec<crate::store_types::RecGroupDefinition>,
    pub(crate) signatures: Vec<Option<Signature>>,
    pub(crate) gc_types: Vec<GcType>,
    pub(crate) functions: Vec<Function>,
    pub(crate) exports: BTreeMap<String, Export>,
    pub(crate) memories: Vec<MemoryType>,
    pub(crate) globals: Vec<GlobalDefinition>,
    pub(crate) data: Vec<DataSegment>,
    pub(crate) start: Option<u32>,
    pub(crate) tables: Vec<TableDefinition>,
    pub(crate) elements: Vec<ElementSegment>,
    pub(crate) tags: Vec<crate::exception_types::TagDefinition>,
}
#[derive(Debug, Copy, Clone)]
pub(crate) enum Export {
    Function(u32),
    Memory(u32),
    Global(u32),
    Table(u32),
    Tag(u32),
}
#[derive(Debug)]
pub(crate) struct ElementSegment {
    pub mode: ElementMode,
    pub values: Vec<Vec<ConstantInstruction>>,
}
#[derive(Debug)]
pub(crate) struct TableDefinition {
    pub ty: TableType,
    pub initial: Vec<ConstantInstruction>,
}
#[derive(Debug)]
pub(crate) enum ElementMode {
    Passive,
    Declarative,
    Active {
        table: u32,
        offset: Vec<ConstantInstruction>,
    },
}
#[derive(Debug)]
pub(crate) struct GlobalDefinition {
    pub ty: ValueType,
    pub mutable: bool,
    pub initial: Vec<ConstantInstruction>,
}
#[derive(Debug)]
pub(crate) struct DataSegment {
    pub mode: DataMode,
    pub bytes: Vec<u8>,
}
#[derive(Debug)]
pub(crate) enum DataMode {
    Passive,
    Active {
        memory: u32,
        offset: Vec<ConstantInstruction>,
    },
}
#[derive(Debug, Copy, Clone)]
pub(crate) enum ConstantInstruction {
    RefFunc(u32),
    Gc(crate::gc_instruction_types::GcInstruction),
    Value(Value),
    GlobalGet(u32),
    I32(IntegerBinary),
    I64(IntegerBinary),
}
#[derive(Debug, Copy, Clone)]
pub(crate) struct MemoryArgument {
    pub memory: u32,
    pub offset: u64,
}
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Signature {
    pub params: Vec<ValueType>,
    pub results: Vec<ValueType>,
}
#[derive(Debug)]
pub(crate) struct Function {
    #[cfg(feature = "register-interpreter")]
    pub register: Option<crate::execution::register::types::Program>,
    pub signature: usize,
    pub implicit_function_label: bool,
    pub locals: Vec<ValueType>,
    pub code: Vec<LocatedInstruction>,
    pub controls: Vec<Control>,
    pub branch_tables: Vec<BranchTable>,
    pub handlers: Vec<crate::exception_types::ExceptionHandler>,
}
#[derive(Debug)]
pub(crate) enum FrameResult {
    Returned(Vec<Value>),
    Tail {
        callee: u32,
        arguments: Vec<Value>,
    },
    Call {
        callee: u32,
        arguments: Vec<Value>,
        continuation: FrameState,
    },
}
#[derive(Debug)]
pub(crate) struct FrameState {
    pub instance: crate::store_address::InstanceId,
    pub function: u32,
    pub locals: Vec<Option<Value>>,
    pub stack: Vec<Value>,
    pub labels: Vec<Label>,
    pub pc: usize,
}
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub(crate) enum ControlKind {
    Function,
    Block,
    Loop,
    If,
    Try,
}
#[derive(Debug, Copy, Clone)]
pub(crate) struct Control {
    pub kind: ControlKind,
    pub parameters: usize,
    pub results: usize,
    pub body: usize,
    pub end: usize,
    pub alternative: Option<usize>,
}
#[derive(Debug)]
pub(crate) struct BranchTable {
    pub targets: Vec<u32>,
    pub default: u32,
}
#[derive(Debug, Copy, Clone)]
pub(crate) struct Label {
    pub handler: Option<usize>,
    pub kind: ControlKind,
    pub base: usize,
    pub branch_arity: usize,
    pub results: usize,
    pub branch_pc: usize,
}
#[derive(Debug, Copy, Clone)]
pub(crate) struct LocatedInstruction {
    pub offset: usize,
    pub operation: Instruction,
}
#[derive(Debug, Copy, Clone)]
pub(crate) enum Instruction {
    Gc(crate::gc_instruction_types::GcInstruction),
    TryEnter(usize),
    Throw(u32),
    ThrowRef,
    RefAsNonNull,
    BrOnNull(u32),
    BrOnNonNull(u32),
    BrOnCast {
        depth: u32,
        source: ReferenceType,
        target: ReferenceType,
        fail: bool,
    },
    Const(Value),
    LocalGet(u32),
    LocalSet(u32),
    LocalTee(u32),
    Drop,
    Select,
    I32Binary(IntegerBinary),
    I64Binary(IntegerBinary),
    I32Unary(IntegerUnary),
    I64Unary(IntegerUnary),
    IntegerConvert(IntegerConversion),
    FloatUnary(FloatUnary),
    FloatBinary(FloatBinary),
    NumericConvert(NumericConversion),
    Simd(SimdInstruction),
    SimdMemory {
        operation: SimdMemoryOp,
        argument: MemoryArgument,
    },
    GlobalGet(u32),
    GlobalSet(u32),
    Load(MemoryLoad, MemoryArgument),
    Store(MemoryStore, MemoryArgument),
    MemorySize(u32),
    MemoryGrow(u32),
    MemoryFill(u32),
    MemoryCopy {
        destination: u32,
        source: u32,
    },
    MemoryInit {
        memory: u32,
        data: u32,
    },
    DataDrop(u32),
    TableGet(u32),
    TableSet(u32),
    TableSize(u32),
    TableGrow(u32),
    TableFill(u32),
    TableCopy {
        destination: u32,
        source: u32,
    },
    TableInit {
        table: u32,
        element: u32,
    },
    ElementDrop(u32),
    RefNull(ReferenceKind),
    RefFunc(u32),
    RefIsNull,
    CallIndirect {
        table: u32,
        signature: usize,
        tail: bool,
    },
    CallRef {
        signature: usize,
        tail: bool,
    },
    TailCall(u32),
    I32Eqz,
    I64Eqz,
    Call(u32),
    Enter(usize),
    Else,
    Br(u32),
    BrIf(u32),
    BrTable(usize),
    Return,
    End,
    Unreachable,
    Nop,
}
#[derive(Debug, Copy, Clone)]
pub(crate) enum IntegerBinary {
    Add,
    Sub,
    Mul,
    DivS,
    DivU,
    RemS,
    RemU,
    And,
    Or,
    Xor,
    Shl,
    ShrS,
    ShrU,
    Rotl,
    Rotr,
    Eq,
    Ne,
    LtS,
    LtU,
    GtS,
    GtU,
    LeS,
    LeU,
    GeS,
    GeU,
}
#[derive(Debug, Copy, Clone)]
pub(crate) enum IntegerUnary {
    Clz,
    Ctz,
    Popcnt,
}
#[derive(Debug, Copy, Clone)]
pub(crate) enum IntegerConversion {
    I32WrapI64,
    I64ExtendI32S,
    I64ExtendI32U,
    I32Extend8S,
    I32Extend16S,
    I64Extend8S,
    I64Extend16S,
    I64Extend32S,
}

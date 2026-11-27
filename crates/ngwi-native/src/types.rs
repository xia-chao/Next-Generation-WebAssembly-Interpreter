/*!
受限原生程序、不可伪造的编译产物及固定布局上下文；槽位和跳转由生成器校验。
*/
#![forbid(unsafe_code)]

#[derive(Debug, Copy, Clone)]
pub enum Binary {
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
pub enum Unary {
    Clz,
    Ctz,
    Popcnt,
}

#[derive(Debug, Copy, Clone)]
pub struct Transfer {
    pub target: usize,
    pub source: usize,
    pub destination: usize,
    pub arity: usize,
    pub height: usize,
}

#[derive(Debug, Copy, Clone)]
pub enum Operation {
    Constant {
        destination: usize,
        value: i32,
    },
    Copy {
        source: usize,
        destination: usize,
    },
    Binary {
        operation: Binary,
        lhs: usize,
        rhs: usize,
    },
    Unary {
        operation: Unary,
        value: usize,
    },
    Eqz(usize),
    Select {
        lhs: usize,
        rhs: usize,
        condition: usize,
    },
    Enter {
        labels_before: usize,
    },
    Transfer(Transfer),
    BranchIf {
        condition: usize,
        taken: Transfer,
    },
    If {
        condition: usize,
        labels_before: usize,
        alternative: usize,
    },
    BranchTable {
        selector: usize,
        table: usize,
    },
    Noop,
    Unreachable,
}

#[derive(Debug, Copy, Clone)]
pub struct Step {
    pub operation: Operation,
    pub offset: usize,
    pub stack_after: usize,
}

#[derive(Debug)]
pub struct Program {
    pub code: Vec<Step>,
    pub parameters: usize,
    pub locals: usize,
    pub slots: usize,
    pub results: usize,
    pub branch_tables: Vec<Vec<Transfer>>,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Status {
    Returned,
    Fuel,
    OperandLimit,
    LabelLimit,
    Unreachable,
    DivisionByZero,
    IntegerOverflow,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Exit {
    pub status: Status,
    pub offset: usize,
    pub remaining_fuel: u64,
    pub results: Vec<i32>,
}

pub struct CompiledFunction {
    pub(crate) memory: crate::platform::Memory,
    pub(crate) parameters: usize,
    pub(crate) locals: usize,
    pub(crate) slots: usize,
    pub(crate) results: usize,
    pub(crate) code_bytes: usize,
}

pub(crate) struct Image {
    pub words: Vec<u32>,
}

#[repr(C)]
pub(crate) struct Context {
    pub slots: *mut i32,
    pub fuel: u64,
    pub max_stack: u64,
    pub status: u64,
    pub offset: u64,
}

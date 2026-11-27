/*!
寄存器程序的操作数、预解析分支和原始指令边界；每条记录仍对应一条原指令。
*/
use crate::{types::IntegerUnary, Trap};

pub(crate) type BinaryHandler = fn(i32, i32) -> Result<i32, Trap>;

#[derive(Debug, Copy, Clone)]
#[cfg(feature = "register-interpreter")]
pub(crate) struct BinaryTail<B = BinaryHandler> {
    pub operation: B,
    pub lhs: usize,
    pub rhs: usize,
    pub offset: usize,
    pub stack_after: usize,
}

#[derive(Debug)]
pub(crate) struct Program<B = BinaryHandler> {
    pub code: Vec<Instruction<B>>,
    pub locals: usize,
    pub slots: usize,
    pub results: usize,
    #[cfg(feature = "native-jit")]
    pub branch_tables: Vec<Vec<Transfer>>,
}
#[derive(Debug, Copy, Clone)]
pub(crate) struct Instruction<B = BinaryHandler> {
    pub operation: Operation<B>,
    pub offset: usize,
    pub stack_after: usize,
}
#[derive(Debug, Copy, Clone)]
pub(crate) struct Transfer {
    pub target: usize,
    pub source: usize,
    pub destination: usize,
    pub arity: usize,
    pub height: usize,
}
#[derive(Debug, Copy, Clone)]
pub(crate) enum Operation<B = BinaryHandler> {
    Constant {
        destination: usize,
        value: i32,
    },
    Copy {
        source: usize,
        destination: usize,
    },
    #[cfg(feature = "register-interpreter")]
    CopyBinary {
        source: usize,
        destination: usize,
        tail: BinaryTail<B>,
    },
    #[cfg(feature = "register-interpreter")]
    ConstantBinary {
        destination: usize,
        value: i32,
        tail: BinaryTail<B>,
    },
    Binary {
        operation: B,
        lhs: usize,
        rhs: usize,
    },
    Unary {
        operation: IntegerUnary,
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
    #[cfg(feature = "native-jit")]
    If {
        condition: usize,
        labels_before: usize,
        alternative: usize,
    },
    #[cfg(feature = "native-jit")]
    BranchTable {
        selector: usize,
        table: usize,
    },
    Noop,
    Unreachable,
}

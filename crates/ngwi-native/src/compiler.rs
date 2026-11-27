/*!
每个原指令拥有独立燃料入口和位置出口；只生成已检查槽位与有界相对分支的叶代码。
*/
#![forbid(unsafe_code)]

pub(crate) mod lowering {
    use crate::{
        encoding::encoder as a64,
        types::{Context, Image},
        Binary, NativeError, Operation, Program, Status, Transfer,
    };
    use std::mem::offset_of;

    enum Jump {
        Always,
        Zero(u8, bool),
        Condition(u8),
    }
    struct Patch {
        word: usize,
        label: usize,
        kind: Jump,
    }
    struct Failure {
        label: usize,
        status: Status,
        offset: usize,
    }
    struct Assembler {
        words: Vec<u32>,
        labels: Vec<Option<usize>>,
        patches: Vec<Patch>,
        failures: Vec<Failure>,
        budget: usize,
    }

    impl Assembler {
        fn emit(&mut self, word: Result<u32, NativeError>) -> Result<(), NativeError> {
            if self.words.len() >= self.budget {
                return Err(NativeError::Budget);
            }
            self.words
                .try_reserve(1)
                .map_err(|_| NativeError::Allocation)?;
            self.words.push(word?);
            Ok(())
        }
        fn label(&mut self) -> usize {
            let label = self.labels.len();
            self.labels.push(None);
            label
        }
        fn bind(&mut self, label: usize) -> Result<(), NativeError> {
            let slot = self
                .labels
                .get_mut(label)
                .ok_or(NativeError::Program("label"))?;
            if slot.is_some() {
                return Err(NativeError::Program("duplicate label"));
            }
            *slot = Some(self.words.len());
            Ok(())
        }
        fn jump(&mut self, label: usize, kind: Jump) -> Result<(), NativeError> {
            self.patches.push(Patch {
                word: self.words.len(),
                label,
                kind,
            });
            self.emit(Ok(0))
        }
        fn failure(&mut self, status: Status, offset: usize) -> usize {
            let label = self.label();
            self.failures.push(Failure {
                label,
                status,
                offset,
            });
            label
        }
        fn constant(&mut self, rd: u8, value: u64, wide: bool) -> Result<(), NativeError> {
            let low =
                u16::try_from(value & 0xffff).map_err(|_| NativeError::Encoding("constant"))?;
            self.emit(a64::movz(rd, low, 0, wide))?;
            let shifts: &[u8] = if wide { &[16, 32, 48] } else { &[16] };
            for &shift in shifts {
                let part = u16::try_from((value >> shift) & 0xffff)
                    .map_err(|_| NativeError::Encoding("constant part"))?;
                if part != 0 {
                    self.emit(a64::movk(rd, part, shift, wide))?;
                }
            }
            Ok(())
        }
        fn load_slot(&mut self, register: u8, slot: usize) -> Result<(), NativeError> {
            self.emit(a64::load(
                register,
                1,
                slot.checked_mul(4)
                    .ok_or(NativeError::Program("slot offset"))?,
                false,
            ))
        }
        fn store_slot(&mut self, register: u8, slot: usize) -> Result<(), NativeError> {
            self.emit(a64::store(
                register,
                1,
                slot.checked_mul(4)
                    .ok_or(NativeError::Program("slot offset"))?,
                false,
            ))
        }
        fn transfer(&mut self, transfer: Transfer) -> Result<(), NativeError> {
            /*
            与 copy_within 同样处理重叠，控制流传参不能被前面的写入覆盖。
            */
            for index in 0..transfer.arity {
                let index = if transfer.destination > transfer.source {
                    transfer.arity - 1 - index
                } else {
                    index
                };
                self.load_slot(4, transfer.source + index)?;
                self.store_slot(4, transfer.destination + index)?;
            }
            Ok(())
        }
        fn limit(
            &mut self,
            count: usize,
            status: Status,
            offset: usize,
        ) -> Result<(), NativeError> {
            self.constant(
                6,
                u64::try_from(count).map_err(|_| NativeError::Program("limit"))?,
                true,
            )?;
            self.emit(a64::compare(8, 6, true))?;
            let fail = self.failure(status, offset);
            self.jump(fail, Jump::Condition(3))
        }
        fn binary(
            &mut self,
            operation: Binary,
            lhs: usize,
            rhs: usize,
            offset: usize,
        ) -> Result<(), NativeError> {
            self.load_slot(4, lhs)?;
            self.load_slot(5, rhs)?;
            if matches!(
                operation,
                Binary::DivS | Binary::DivU | Binary::RemS | Binary::RemU
            ) {
                let fail = self.failure(Status::DivisionByZero, offset);
                self.jump(fail, Jump::Zero(5, false))?;
            }
            if matches!(operation, Binary::DivS) {
                self.constant(6, 0x8000_0000, false)?;
                self.emit(a64::compare(4, 6, false))?;
                let normal = self.label();
                self.jump(normal, Jump::Condition(1))?;
                self.constant(6, 0xffff_ffff, false)?;
                self.emit(a64::compare(5, 6, false))?;
                let fail = self.failure(Status::IntegerOverflow, offset);
                self.jump(fail, Jump::Condition(0))?;
                self.bind(normal)?;
            }
            match operation {
                Binary::Add => self.emit(a64::add(4, 4, 5, false))?,
                Binary::Sub => self.emit(a64::sub(4, 4, 5, false))?,
                Binary::Mul => self.emit(a64::mul32(4, 4, 5))?,
                Binary::And => self.emit(a64::logic32(4, 4, 5, 0))?,
                Binary::Or => self.emit(a64::logic32(4, 4, 5, 1))?,
                Binary::Xor => self.emit(a64::logic32(4, 4, 5, 2))?,
                Binary::Shl => self.emit(a64::shift32(4, 4, 5, false, false))?,
                Binary::ShrS => self.emit(a64::shift32(4, 4, 5, true, true))?,
                Binary::ShrU => self.emit(a64::shift32(4, 4, 5, true, false))?,
                Binary::Rotr => self.emit(a64::rotate_right32(4, 4, 5))?,
                Binary::Rotl => {
                    self.emit(a64::negate32(6, 5))?;
                    self.emit(a64::rotate_right32(4, 4, 6))?;
                }
                Binary::DivS | Binary::DivU => {
                    self.emit(a64::divide32(4, 4, 5, matches!(operation, Binary::DivS)))?
                }
                Binary::RemS | Binary::RemU => {
                    self.emit(a64::divide32(6, 4, 5, matches!(operation, Binary::RemS)))?;
                    self.emit(a64::msub32(4, 6, 5, 4))?;
                }
                comparison => {
                    let condition = match comparison {
                        Binary::Eq => 0,
                        Binary::Ne => 1,
                        Binary::LtS => 11,
                        Binary::LtU => 3,
                        Binary::GtS => 12,
                        Binary::GtU => 8,
                        Binary::LeS => 13,
                        Binary::LeU => 9,
                        Binary::GeS => 10,
                        Binary::GeU => 2,
                        _ => return Err(NativeError::Program("comparison")),
                    };
                    self.emit(a64::compare(4, 5, false))?;
                    self.emit(a64::cset32(4, condition))?;
                }
            }
            self.store_slot(4, lhs)
        }
        fn finish(mut self) -> Result<Image, NativeError> {
            for patch in self.patches {
                let target = self
                    .labels
                    .get(patch.label)
                    .and_then(|v| *v)
                    .ok_or(NativeError::Program("unbound label"))?;
                let delta = i64::try_from(target).map_err(|_| NativeError::Budget)?
                    - i64::try_from(patch.word).map_err(|_| NativeError::Budget)?;
                let delta = i32::try_from(delta).map_err(|_| NativeError::Budget)?;
                let word = match patch.kind {
                    Jump::Always => a64::branch(delta)?,
                    Jump::Zero(register, wide) => a64::cbz(register, delta, wide)?,
                    Jump::Condition(condition) => a64::branch_cond(condition, delta)?,
                };
                *self
                    .words
                    .get_mut(patch.word)
                    .ok_or(NativeError::Program("patch"))? = word;
            }
            Ok(Image { words: self.words })
        }
    }

    fn validate(program: &Program) -> Result<(), NativeError> {
        if program.slots > 4096
            || program.code.is_empty()
            || program.code.len() > 4096
            || program.parameters > program.locals
            || program.locals > program.slots
            || program.results > program.slots - program.locals
        {
            return Err(NativeError::Program("shape"));
        }
        let slot = |index| {
            if index < program.slots {
                Ok(())
            } else {
                Err(NativeError::Program("slot"))
            }
        };
        let transfer = |v: Transfer| {
            if v.target > program.code.len()
                || v.source > program.slots
                || v.destination > program.slots
                || v.arity > program.slots - v.source
                || v.arity > program.slots - v.destination
            {
                Err(NativeError::Program("transfer"))
            } else {
                Ok(())
            }
        };
        for step in &program.code {
            match step.operation {
                Operation::Constant { destination, .. } => slot(destination)?,
                Operation::Copy {
                    source,
                    destination,
                } => {
                    slot(source)?;
                    slot(destination)?;
                }
                Operation::Binary { lhs, rhs, .. } => {
                    slot(lhs)?;
                    slot(rhs)?;
                }
                Operation::Eqz(value) | Operation::Unary { value, .. } => slot(value)?,
                Operation::Select {
                    lhs,
                    rhs,
                    condition,
                } => {
                    slot(lhs)?;
                    slot(rhs)?;
                    slot(condition)?;
                }
                Operation::If {
                    condition,
                    alternative,
                    ..
                } => {
                    slot(condition)?;
                    if alternative >= program.code.len() {
                        return Err(NativeError::Program("alternative"));
                    }
                }
                Operation::BranchTable { selector, table } => {
                    slot(selector)?;
                    let targets = program
                        .branch_tables
                        .get(table)
                        .ok_or(NativeError::Program("branch table"))?;
                    if targets.is_empty() || targets.len() > 4096 {
                        return Err(NativeError::Program("branch table shape"));
                    }
                    for &target in targets {
                        transfer(target)?;
                    }
                }
                Operation::Transfer(v) => transfer(v)?,
                Operation::BranchIf { condition, taken } => {
                    slot(condition)?;
                    transfer(taken)?;
                }
                _ => {}
            }
        }
        Ok(())
    }

    pub fn compile(program: &Program, budget_bytes: usize) -> Result<Image, NativeError> {
        validate(program)?;
        if !(4..=1_048_576).contains(&budget_bytes) {
            return Err(NativeError::Budget);
        }
        let mut a = Assembler {
            words: Vec::new(),
            labels: Vec::new(),
            patches: Vec::new(),
            failures: Vec::new(),
            budget: budget_bytes / 4,
        };
        let entries = (0..=program.code.len())
            .map(|_| a.label())
            .collect::<Vec<_>>();
        let exit = a.label();
        a.emit(a64::load(1, 0, offset_of!(Context, slots), true))?;
        a.emit(a64::load(2, 0, offset_of!(Context, fuel), true))?;
        a.emit(a64::load(8, 0, offset_of!(Context, max_stack), true))?;
        a.constant(7, 1, true)?;
        for (pc, step) in program.code.iter().enumerate() {
            a.bind(entries[pc])?;
            let fuel_fail = a.failure(Status::Fuel, step.offset);
            a.jump(fuel_fail, Jump::Zero(2, true))?;
            a.emit(a64::sub(2, 2, 7, true))?;
            let mut next = pc + 1;
            match step.operation {
                Operation::Constant { destination, value } => {
                    a.constant(4, u64::from(u32::from_ne_bytes(value.to_ne_bytes())), false)?;
                    a.store_slot(4, destination)?;
                }
                Operation::Copy {
                    source,
                    destination,
                } => {
                    a.load_slot(4, source)?;
                    a.store_slot(4, destination)?;
                }
                Operation::Binary {
                    operation,
                    lhs,
                    rhs,
                } => a.binary(operation, lhs, rhs, step.offset)?,
                Operation::Unary { operation, value } => {
                    a.load_slot(4, value)?;
                    crate::unary::generation::emit(operation, |word| a.emit(word))?;
                    a.store_slot(4, value)?;
                }
                Operation::Eqz(slot) => {
                    a.load_slot(4, slot)?;
                    a.emit(a64::compare(4, 31, false))?;
                    a.emit(a64::cset32(4, 0))?;
                    a.store_slot(4, slot)?;
                }
                Operation::Select {
                    lhs,
                    rhs,
                    condition,
                } => {
                    a.load_slot(4, condition)?;
                    let choose_rhs = a.label();
                    let selected = a.label();
                    a.jump(choose_rhs, Jump::Zero(4, false))?;
                    a.jump(selected, Jump::Always)?;
                    a.bind(choose_rhs)?;
                    a.load_slot(4, rhs)?;
                    a.store_slot(4, lhs)?;
                    a.bind(selected)?;
                }
                Operation::Enter { labels_before } => {
                    a.limit(labels_before, Status::LabelLimit, step.offset)?
                }
                Operation::Transfer(v) => {
                    a.transfer(v)?;
                    next = v.target;
                }
                Operation::BranchIf { condition, taken } => {
                    a.load_slot(4, condition)?;
                    let fallthrough = a.label();
                    a.jump(fallthrough, Jump::Zero(4, false))?;
                    a.transfer(taken)?;
                    a.limit(taken.height, Status::OperandLimit, step.offset)?;
                    a.jump(entries[taken.target], Jump::Always)?;
                    a.bind(fallthrough)?;
                }
                Operation::If {
                    condition,
                    labels_before,
                    alternative,
                } => {
                    a.limit(labels_before, Status::LabelLimit, step.offset)?;
                    a.limit(step.stack_after, Status::OperandLimit, step.offset)?;
                    a.load_slot(4, condition)?;
                    a.jump(entries[alternative], Jump::Zero(4, false))?;
                }
                Operation::BranchTable { selector, table } => {
                    let targets = &program.branch_tables[table];
                    a.load_slot(4, selector)?;
                    for (index, target) in targets.iter().enumerate() {
                        let remaining = a.label();
                        if index + 1 != targets.len() {
                            a.constant(
                                5,
                                u64::try_from(index).map_err(|_| NativeError::Budget)?,
                                false,
                            )?;
                            a.emit(a64::compare(4, 5, false))?;
                            a.jump(remaining, Jump::Condition(1))?;
                        }
                        a.transfer(*target)?;
                        a.limit(target.height, Status::OperandLimit, step.offset)?;
                        a.jump(entries[target.target], Jump::Always)?;
                        a.bind(remaining)?;
                    }
                }
                Operation::Noop => {}
                Operation::Unreachable => {
                    let fail = a.failure(Status::Unreachable, step.offset);
                    a.jump(fail, Jump::Always)?;
                }
            }
            a.limit(step.stack_after, Status::OperandLimit, step.offset)?;
            if next != pc + 1 {
                a.jump(entries[next], Jump::Always)?;
            }
        }
        a.bind(entries[program.code.len()])?;
        a.constant(4, 0, true)?;
        a.constant(5, 0, true)?;
        a.jump(exit, Jump::Always)?;
        let failures = std::mem::take(&mut a.failures);
        for failure in failures {
            a.bind(failure.label)?;
            a.constant(
                4,
                match failure.status {
                    Status::Returned => 0,
                    Status::Fuel => 1,
                    Status::OperandLimit => 2,
                    Status::LabelLimit => 3,
                    Status::Unreachable => 4,
                    Status::DivisionByZero => 5,
                    Status::IntegerOverflow => 6,
                },
                true,
            )?;
            a.constant(
                5,
                u64::try_from(failure.offset).map_err(|_| NativeError::Program("Wasm offset"))?,
                true,
            )?;
            a.jump(exit, Jump::Always)?;
        }
        a.bind(exit)?;
        a.emit(a64::store(2, 0, offset_of!(Context, fuel), true))?;
        a.emit(a64::store(4, 0, offset_of!(Context, status), true))?;
        a.emit(a64::store(5, 0, offset_of!(Context, offset), true))?;
        a.emit(Ok(a64::ret()))?;
        a.finish()
    }
}

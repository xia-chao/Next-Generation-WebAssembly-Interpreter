/*!
从验证后的纯整数循环计算操作数槽与控制流高度；不闭合或不支持时整函数回退。
*/
pub(crate) mod compiler {
    #[cfg(feature = "register-interpreter")]
    use super::super::types::BinaryTail;
    use super::super::types::{Instruction, Operation, Program, Transfer};
    use crate::types::{ControlKind, Function, Instruction as Source, IntegerBinary, Signature};
    use crate::{Value, ValueType};
    use std::collections::VecDeque;

    /**
    每个原始栈位置拥有独立槽，不能把局部读取别名化，否则后续 local.set 会改坏已读值。
    */
    #[cfg(feature = "register-interpreter")]
    pub fn compile(function: &Function, signature: &Signature) -> Option<Program> {
        let mut program = lower(
            function,
            signature,
            true,
            super::super::arithmetic::kernels::select,
        )?;
        fuse(&mut program.code);
        Some(program)
    }

    #[cfg(feature = "native-jit")]
    pub fn native(function: &Function, signature: &Signature) -> Option<Program<IntegerBinary>> {
        lower(function, signature, false, |operation| operation)
    }

    fn lower<B: Copy>(
        function: &Function,
        signature: &Signature,
        require_loop: bool,
        select_binary: impl Fn(IntegerBinary) -> B,
    ) -> Option<Program<B>> {
        if (require_loop
            && !function
                .controls
                .iter()
                .any(|v| v.kind == ControlKind::Loop))
            || !signature
                .params
                .iter()
                .chain(&signature.results)
                .chain(&function.locals)
                .all(|ty| *ty == ValueType::I32)
            || function.controls.iter().any(|v| {
                !matches!(v.kind, ControlKind::Block | ControlKind::Loop)
                    && (require_loop || v.kind != ControlKind::If)
            })
            || function.code.iter().any(|v| {
                !(matches!(
                    v.operation,
                    Source::Const(Value::I32(_))
                        | Source::LocalGet(_)
                        | Source::LocalSet(_)
                        | Source::LocalTee(_)
                        | Source::I32Binary(_)
                        | Source::I32Unary(_)
                        | Source::I32Eqz
                        | Source::Drop
                        | Source::Select
                        | Source::Enter(_)
                        | Source::End
                        | Source::Br(_)
                        | Source::BrIf(_)
                        | Source::Return
                        | Source::Unreachable
                        | Source::Nop
                ) || (!require_loop && matches!(v.operation, Source::Else | Source::BrTable(_))))
            })
        {
            return None;
        }
        let locals = signature.params.len().checked_add(function.locals.len())?;
        let root = function.controls.len();
        let mut parents = vec![root; root.checked_add(1)?];
        let mut open = vec![root];
        let mut owners = Vec::with_capacity(function.code.len());
        let mut depths = Vec::with_capacity(function.code.len());
        for instruction in &function.code {
            let owner = *open.last()?;
            owners.push(owner);
            depths.push(open.len());
            match instruction.operation {
                Source::Enter(control) => {
                    *parents.get_mut(control)? = owner;
                    open.push(control);
                }
                Source::End => {
                    open.pop()?;
                }
                _ => {}
            }
        }
        if !open.is_empty() {
            return None;
        }
        let mut bases = vec![None; parents.len()];
        bases[root] = Some(0);
        let mut heights = vec![None; function.code.len()];
        *heights.first_mut()? = Some(0usize);
        let mut queue = VecDeque::from([0usize]);
        let mut code = function
            .code
            .iter()
            .map(|v| Instruction {
                operation: Operation::Unreachable,
                offset: v.offset,
                stack_after: 0,
            })
            .collect::<Vec<_>>();
        #[cfg(feature = "native-jit")]
        let mut branch_tables = Vec::with_capacity(function.branch_tables.len());
        let mut maximum = signature.results.len();
        while let Some(pc) = queue.pop_front() {
            let height = *heights.get(pc)?.as_ref()?;
            maximum = maximum.max(height);
            let source = function.code.get(pc)?;
            let mut after = height;
            let mut next = Some(pc.checked_add(1)?);
            let mut taken = None;
            #[cfg(feature = "native-jit")]
            let mut additional_edges = Vec::new();
            #[cfg(not(feature = "native-jit"))]
            let additional_edges: Vec<(usize, usize)> = Vec::new();
            let slot = |position: usize| locals.checked_add(position);
            let transfer = |owner: usize, height: usize| -> Option<Transfer> {
                let base = *bases.get(owner)?.as_ref()?;
                let (target, arity) = if owner == root {
                    (function.code.len(), signature.results.len())
                } else {
                    let control = function.controls.get(owner)?;
                    if control.kind == ControlKind::Loop {
                        (control.body, control.parameters)
                    } else {
                        (control.end.checked_add(1)?, control.results)
                    }
                };
                let first = height.checked_sub(arity)?;
                if first < base {
                    return None;
                }
                Some(Transfer {
                    target,
                    source: slot(first)?,
                    destination: slot(base)?,
                    arity,
                    height: base.checked_add(arity)?,
                })
            };
            let resolve = |depth: u32| -> Option<usize> {
                let depth = usize::try_from(depth).ok()?;
                if depth >= *depths.get(pc)? {
                    return None;
                }
                let mut owner = *owners.get(pc)?;
                for _ in 0..depth {
                    owner = *parents.get(owner)?;
                }
                Some(owner)
            };
            let operation = match source.operation {
                Source::Nop => Operation::Noop,
                Source::Const(Value::I32(value)) => {
                    after = height.checked_add(1)?;
                    Operation::Constant {
                        destination: slot(height)?,
                        value,
                    }
                }
                Source::LocalGet(index) => {
                    let index = usize::try_from(index).ok()?;
                    if index >= locals {
                        return None;
                    }
                    after = height.checked_add(1)?;
                    Operation::Copy {
                        source: index,
                        destination: slot(height)?,
                    }
                }
                Source::LocalSet(index) | Source::LocalTee(index) => {
                    let index = usize::try_from(index).ok()?;
                    if index >= locals {
                        return None;
                    }
                    let position = height.checked_sub(1)?;
                    if matches!(source.operation, Source::LocalSet(_)) {
                        after = position;
                    }
                    Operation::Copy {
                        source: slot(position)?,
                        destination: index,
                    }
                }
                Source::I32Binary(operation) => {
                    after = height.checked_sub(1)?;
                    Operation::Binary {
                        operation: select_binary(operation),
                        lhs: slot(height.checked_sub(2)?)?,
                        rhs: slot(after)?,
                    }
                }
                Source::I32Unary(operation) => Operation::Unary {
                    operation,
                    value: slot(height.checked_sub(1)?)?,
                },
                Source::I32Eqz => Operation::Eqz(slot(height.checked_sub(1)?)?),
                Source::Drop => {
                    after = height.checked_sub(1)?;
                    Operation::Noop
                }
                Source::Select => {
                    after = height.checked_sub(2)?;
                    Operation::Select {
                        lhs: slot(height.checked_sub(3)?)?,
                        rhs: slot(after)?,
                        condition: slot(height.checked_sub(1)?)?,
                    }
                }
                Source::Enter(control) => {
                    let descriptor = function.controls.get(control)?;
                    if descriptor.kind == ControlKind::If {
                        after = height.checked_sub(1)?;
                    }
                    let base = after.checked_sub(descriptor.parameters)?;
                    let old = bases.get_mut(control)?;
                    if old.is_some_and(|v| v != base) {
                        return None;
                    }
                    *old = Some(base);
                    #[cfg(feature = "native-jit")]
                    if descriptor.kind == ControlKind::If {
                        let alternative = descriptor.alternative.unwrap_or(descriptor.end);
                        taken = Some((alternative, after));
                        Operation::If {
                            condition: slot(after)?,
                            labels_before: *depths.get(pc)?,
                            alternative,
                        }
                    } else {
                        Operation::Enter {
                            labels_before: *depths.get(pc)?,
                        }
                    }
                    #[cfg(not(feature = "native-jit"))]
                    {
                        Operation::Enter {
                            labels_before: *depths.get(pc)?,
                        }
                    }
                }
                #[cfg(feature = "native-jit")]
                Source::Else => {
                    let descriptor = function.controls.get(*owners.get(pc)?)?;
                    if descriptor.kind != ControlKind::If {
                        return None;
                    }
                    next = Some(descriptor.end);
                    Operation::Transfer(Transfer {
                        target: descriptor.end,
                        source: 0,
                        destination: 0,
                        arity: 0,
                        height,
                    })
                }
                #[cfg(feature = "native-jit")]
                Source::BrTable(index) => {
                    let selector = height.checked_sub(1)?;
                    let source_table = function.branch_tables.get(index)?;
                    let targets = source_table
                        .targets
                        .iter()
                        .copied()
                        .chain(std::iter::once(source_table.default))
                        .map(|depth| transfer(resolve(depth)?, selector))
                        .collect::<Option<Vec<_>>>()?;
                    after = targets.last()?.height;
                    next = None;
                    for branch in &targets {
                        maximum = maximum.max(branch.height);
                        additional_edges.push((branch.target, branch.height));
                    }
                    let table = branch_tables.len();
                    branch_tables.push(targets);
                    Operation::BranchTable {
                        selector: slot(selector)?,
                        table,
                    }
                }
                Source::End => {
                    let owner = *owners.get(pc)?;
                    let base = *bases.get(owner)?.as_ref()?;
                    let arity = if owner == root {
                        signature.results.len()
                    } else {
                        function.controls.get(owner)?.results
                    };
                    let first = height.checked_sub(arity)?;
                    if first < base {
                        return None;
                    }
                    after = base.checked_add(arity)?;
                    Operation::Transfer(Transfer {
                        target: pc.checked_add(1)?,
                        source: slot(first)?,
                        destination: slot(base)?,
                        arity,
                        height: after,
                    })
                }
                Source::Br(depth) => {
                    let branch = transfer(resolve(depth)?, height)?;
                    after = branch.height;
                    next = Some(branch.target);
                    Operation::Transfer(branch)
                }
                Source::BrIf(depth) => {
                    after = height.checked_sub(1)?;
                    let branch = transfer(resolve(depth)?, after)?;
                    taken = Some((branch.target, branch.height));
                    Operation::BranchIf {
                        condition: slot(after)?,
                        taken: branch,
                    }
                }
                Source::Return => {
                    let branch = transfer(root, height)?;
                    after = branch.height;
                    next = Some(branch.target);
                    Operation::Transfer(branch)
                }
                Source::Unreachable => {
                    next = None;
                    Operation::Unreachable
                }
                _ => return None,
            };
            maximum = maximum.max(after);
            code[pc] = Instruction {
                operation,
                offset: source.offset,
                stack_after: after,
            };
            for (target, target_height) in next
                .map(|v| (v, after))
                .into_iter()
                .chain(taken)
                .chain(additional_edges)
            {
                if target == code.len() {
                    if target_height != signature.results.len() {
                        return None;
                    }
                    continue;
                }
                let old = heights.get_mut(target)?;
                match *old {
                    Some(previous) if previous != target_height => return None,
                    Some(_) => {}
                    None => {
                        *old = Some(target_height);
                        queue.push_back(target);
                    }
                }
            }
        }
        Some(Program {
            code,
            locals,
            slots: locals.checked_add(maximum)?,
            results: signature.results.len(),
            #[cfg(feature = "native-jit")]
            branch_tables,
        })
    }

    #[cfg(feature = "register-interpreter")]
    fn fuse<B: Copy>(code: &mut [Instruction<B>]) {
        /*
        融合相邻的搬值与算术，保留第二条指令及全部原始目标索引。
        */
        for pc in 0..code.len().saturating_sub(1) {
            let second = code[pc + 1];
            let Operation::Binary {
                operation,
                lhs,
                rhs,
            } = second.operation
            else {
                continue;
            };
            let tail = BinaryTail {
                operation,
                lhs,
                rhs,
                offset: second.offset,
                stack_after: second.stack_after,
            };
            code[pc].operation = match code[pc].operation {
                Operation::Copy {
                    source,
                    destination,
                } => Operation::CopyBinary {
                    source,
                    destination,
                    tail,
                },
                Operation::Constant { destination, value } => Operation::ConstantBinary {
                    destination,
                    value,
                    tail,
                },
                other => other,
            };
        }
    }
}

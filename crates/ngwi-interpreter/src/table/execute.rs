/*!
表指令由实例统一验证真实引用兼容性，表存储只承担边界与资源检查；间接调用保留规范失败位置。
*/
use crate::reference_types::{ReferenceKind as K, ReferenceType, ReferenceValue as R};
use crate::table_error::TableAccessError;
use crate::table_types::Table;
use crate::types::Instruction;
use crate::{store_types::Execution, InterpreterError as Error, Trap, Value, ValueType};

impl Execution<'_, '_> {
    fn table_error(error: TableAccessError, function: u32, offset: usize) -> Error {
        match error {
            TableAccessError::OutOfBounds => Error::Trap {
                kind: Trap::TableOutOfBounds,
                function,
                offset,
            },
            #[cfg(test)]
            TableAccessError::TypeMismatch => Error::Invariant("table reference type"),
        }
    }
    fn table_reference(stack: &mut Vec<Value>) -> Result<R, Error> {
        match Self::pop(stack)? {
            Value::Ref(reference) => Ok(reference),
            _ => Err(Error::Invariant("table reference operand")),
        }
    }
    pub(crate) fn table_instruction(
        &mut self,
        operation: Instruction,
        stack: &mut Vec<Value>,
        function: u32,
        offset: usize,
    ) -> Result<(), Error> {
        let failure = |error| Self::table_error(error, function, offset);
        match operation {
            Instruction::TableGet(index) => {
                let table = self
                    .store
                    .tables
                    .get(self.table_index(index)?)
                    .ok_or(Error::Invariant("table.get index"))?;
                let address = Self::address(stack, table.ty.is64)?;
                stack.push(Value::Ref(table.get(address).map_err(failure)?));
            }
            Instruction::TableSet(index) => {
                let index = self.table_index(index)?;
                let ty = self
                    .store
                    .tables
                    .get(index)
                    .ok_or(Error::Invariant("table.set index"))?
                    .ty;
                let reference = Self::table_reference(stack)?;
                let address = Self::address(stack, ty.is64)?;
                if !self
                    .store
                    .matches_value(Value::Ref(reference), ValueType::Ref(ty.element))
                {
                    return Err(Error::Invariant("table.set reference type"));
                }
                self.store
                    .tables
                    .get_mut(index)
                    .ok_or(Error::Invariant("table.set index"))?
                    .set_validated(address, reference)
                    .map_err(failure)?;
            }
            Instruction::TableSize(index) => {
                let table = self
                    .store
                    .tables
                    .get(self.table_index(index)?)
                    .ok_or(Error::Invariant("table.size index"))?;
                stack.push(Self::address_value(table.size(), table.ty.is64)?);
            }
            Instruction::TableGrow(index) => {
                let index = self.table_index(index)?;
                let ty = self
                    .store
                    .tables
                    .get(index)
                    .ok_or(Error::Invariant("table.grow index"))?
                    .ty;
                let delta = Self::address(stack, ty.is64)?;
                let reference = Self::table_reference(stack)?;
                if !self
                    .store
                    .matches_value(Value::Ref(reference), ValueType::Ref(ty.element))
                {
                    return Err(Error::Invariant("table.grow reference type"));
                }
                let other = self
                    .store
                    .tables
                    .iter()
                    .enumerate()
                    .filter(|(position, _)| *position != index)
                    .try_fold(0_usize, |count, (_, table)| {
                        count.checked_add(table.entries.len())
                    })
                    .ok_or(Error::Resource("table elements"))?;
                let budget = self
                    .store
                    .resources
                    .max_table_elements
                    .checked_sub(other)
                    .ok_or(Error::Invariant("table element budget"))?;
                let result = self
                    .store
                    .tables
                    .get_mut(index)
                    .ok_or(Error::Invariant("table.grow index"))?
                    .grow_validated(delta, reference, budget)
                    .map_err(failure)?;
                stack.push(match result {
                    Some(size) => Self::address_value(size, ty.is64)?,
                    None if ty.is64 => Value::I64(-1),
                    None => Value::I32(-1),
                });
            }
            Instruction::TableFill(index) => {
                let index = self.table_index(index)?;
                let ty = self
                    .store
                    .tables
                    .get(index)
                    .ok_or(Error::Invariant("table.fill index"))?
                    .ty;
                let length = Self::address(stack, ty.is64)?;
                let reference = Self::table_reference(stack)?;
                let address = Self::address(stack, ty.is64)?;
                if !self
                    .store
                    .matches_value(Value::Ref(reference), ValueType::Ref(ty.element))
                {
                    return Err(Error::Invariant("table.fill reference type"));
                }
                self.store
                    .tables
                    .get_mut(index)
                    .ok_or(Error::Invariant("table.fill index"))?
                    .fill_validated(address, reference, length)
                    .map_err(failure)?;
            }
            Instruction::TableCopy {
                destination,
                source,
            } => {
                let destination = self.table_index(destination)?;
                let source = self.table_index(source)?;
                let destination_type = self
                    .store
                    .tables
                    .get(destination)
                    .ok_or(Error::Invariant("table.copy destination"))?
                    .ty;
                let source_type = self
                    .store
                    .tables
                    .get(source)
                    .ok_or(Error::Invariant("table.copy source"))?
                    .ty;
                let length = Self::address(stack, destination_type.is64 && source_type.is64)?;
                let source_address = Self::address(stack, source_type.is64)?;
                let destination_address = Self::address(stack, destination_type.is64)?;
                let source_start = usize::try_from(source_address).map_err(|_| Error::Trap {
                    kind: Trap::TableOutOfBounds,
                    function,
                    offset,
                })?;
                let source_end = source_address
                    .checked_add(length)
                    .and_then(|end| usize::try_from(end).ok())
                    .ok_or(Error::Trap {
                        kind: Trap::TableOutOfBounds,
                        function,
                        offset,
                    })?;
                let values = self
                    .store
                    .tables
                    .get(source)
                    .ok_or(Error::Invariant("table.copy source"))?
                    .entries
                    .get(source_start..source_end)
                    .ok_or(Error::Trap {
                        kind: Trap::TableOutOfBounds,
                        function,
                        offset,
                    })?;
                for reference in values {
                    if !self.store.matches_value(
                        Value::Ref(*reference),
                        ValueType::Ref(destination_type.element),
                    ) {
                        return Err(Error::Invariant("table.copy reference type"));
                    }
                }
                Table::copy_validated(
                    &mut self.store.tables,
                    destination,
                    source,
                    destination_address,
                    source_address,
                    length,
                )
                .map_err(failure)?;
            }
            Instruction::TableInit { table, element } => {
                let table = self.table_index(table)?;
                let element = Self::local(element)?;
                let ty = self
                    .store
                    .tables
                    .get(table)
                    .ok_or(Error::Invariant("table.init destination"))?
                    .ty;
                let length = u32::from_le_bytes(Self::i32(stack)?.to_le_bytes());
                let source = u32::from_le_bytes(Self::i32(stack)?.to_le_bytes());
                let destination = Self::address(stack, ty.is64)?;
                let record_index = Self::local(self.instance.index)?;
                let elements = self
                    .record()?
                    .elements
                    .get(element)
                    .ok_or(Error::Invariant("table.init segment"))?
                    .as_deref()
                    .unwrap_or(&[]);
                let source_start = usize::try_from(source).map_err(|_| Error::Trap {
                    kind: Trap::TableOutOfBounds,
                    function,
                    offset,
                })?;
                let source_end = source_start
                    .checked_add(usize::try_from(length).map_err(|_| Error::Trap {
                        kind: Trap::TableOutOfBounds,
                        function,
                        offset,
                    })?)
                    .ok_or(Error::Trap {
                        kind: Trap::TableOutOfBounds,
                        function,
                        offset,
                    })?;
                let selected = elements.get(source_start..source_end).ok_or(Error::Trap {
                    kind: Trap::TableOutOfBounds,
                    function,
                    offset,
                })?;
                for reference in selected {
                    if !self
                        .store
                        .matches_value(Value::Ref(*reference), ValueType::Ref(ty.element))
                    {
                        return Err(Error::Invariant("table.init reference type"));
                    }
                }
                let elements = self
                    .store
                    .instances
                    .get(record_index)
                    .ok_or(Error::InvalidAddress("instance"))?
                    .elements
                    .get(element)
                    .ok_or(Error::Invariant("table.init segment"))?
                    .as_deref()
                    .unwrap_or(&[]);
                self.store
                    .tables
                    .get_mut(table)
                    .ok_or(Error::Invariant("table.init destination"))?
                    .init_validated(destination, source, length, elements)
                    .map_err(failure)?;
            }
            Instruction::ElementDrop(index) => {
                *self
                    .record_mut()?
                    .elements
                    .get_mut(Self::local(index)?)
                    .ok_or(Error::Invariant("element.drop segment"))? = None;
            }
            _ => return Err(Error::Invariant("table instruction dispatcher")),
        }
        Ok(())
    }

    pub(crate) fn indirect_callee(
        &self,
        table: u32,
        signature: usize,
        stack: &mut Vec<Value>,
        function: u32,
        offset: usize,
    ) -> Result<u32, Error> {
        let table = self
            .store
            .tables
            .get(self.table_index(table)?)
            .ok_or(Error::Invariant("indirect call table"))?;
        let address = Self::address(stack, table.ty.is64)?;
        let reference = table
            .get(address)
            .map_err(|error| Self::table_error(error, function, offset))?;
        self.reference_callee(Value::Ref(reference), signature, function, offset)
    }

    pub(crate) fn reference_callee(
        &self,
        reference: Value,
        signature: usize,
        function: u32,
        offset: usize,
    ) -> Result<u32, Error> {
        let Value::Ref(reference) = reference else {
            return Err(Error::Invariant("call reference operand"));
        };
        if matches!(reference, R::Null(_)) {
            return Err(Error::Trap {
                kind: Trap::NullReference,
                function,
                offset,
            });
        }
        let R::Function(callee) = reference else {
            return Err(Error::Trap {
                kind: Trap::IndirectCallTypeMismatch,
                function,
                offset,
            });
        };
        let signature =
            u32::try_from(signature).map_err(|_| Error::Invariant("call signature index"))?;
        if !self.store.matches_value(
            Value::Ref(reference),
            ValueType::Ref(ReferenceType {
                nullable: false,
                kind: K::Concrete(self.type_index(signature)?),
            }),
        ) {
            return Err(Error::Trap {
                kind: Trap::IndirectCallTypeMismatch,
                function,
                offset,
            });
        }
        self.store.check_store(callee.store)?;
        Ok(callee.index)
    }
}

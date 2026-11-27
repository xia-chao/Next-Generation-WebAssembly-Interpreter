/*!
表操作在完整检查边界与元素类别后才写入；复制支持重叠和独立表，失败不产生部分修改。
*/
use crate::error::InterpreterError;
use crate::reference_types::ReferenceValue;
#[cfg(test)]
use crate::reference_types::{ReferenceKind, ReferenceType};
use crate::table_error::TableAccessError;
use crate::table_types::{Table, TableType};
use std::ops::Range;

impl Table {
    pub fn entries(&self) -> &[ReferenceValue] {
        &self.entries
    }

    #[cfg(test)]
    fn matches(ty: ReferenceType, value: ReferenceValue) -> bool {
        let kind = ty.kind;
        match value {
            ReferenceValue::Null(_) => ty.nullable,
            ReferenceValue::Function(_) => kind == ReferenceKind::Function,
            ReferenceValue::External(_) | ReferenceValue::WrappedExternal(_) => {
                kind == ReferenceKind::External
            }
            ReferenceValue::AnyExternal(_) => kind == ReferenceKind::Any,
            ReferenceValue::I31(_) => matches!(
                kind,
                ReferenceKind::I31 | ReferenceKind::Eq | ReferenceKind::Any
            ),
            ReferenceValue::Struct { ty, .. } => {
                matches!(
                    kind,
                    ReferenceKind::Struct | ReferenceKind::Eq | ReferenceKind::Any
                ) || kind == ReferenceKind::Concrete(ty)
            }
            ReferenceValue::Array { ty, .. } => {
                matches!(
                    kind,
                    ReferenceKind::Array | ReferenceKind::Eq | ReferenceKind::Any
                ) || kind == ReferenceKind::Concrete(ty)
            }
            ReferenceValue::Exception(_) => kind == ReferenceKind::Exception,
        }
    }

    #[cfg(test)]
    pub fn new(
        ty: TableType,
        initial: ReferenceValue,
        max_entries: usize,
    ) -> Result<Self, InterpreterError> {
        if !Self::matches(ty.element, initial) {
            return Err(InterpreterError::Invariant("table initial reference type"));
        }
        Self::new_validated(ty, initial, max_entries)
    }

    pub(crate) fn new_validated(
        ty: TableType,
        initial: ReferenceValue,
        max_entries: usize,
    ) -> Result<Self, InterpreterError> {
        let bound = if ty.is64 {
            u64::MAX
        } else {
            u64::from(u32::MAX)
        };
        if ty.minimum > bound
            || ty
                .maximum
                .is_some_and(|maximum| maximum < ty.minimum || maximum > bound)
        {
            return Err(InterpreterError::Invariant("invalid table limits"));
        }
        let length = usize::try_from(ty.minimum)
            .ok()
            .filter(|length| *length <= max_entries)
            .ok_or(InterpreterError::Resource("table entries"))?;
        let mut entries = Vec::new();
        entries
            .try_reserve_exact(length)
            .map_err(|_| InterpreterError::Resource("table entries"))?;
        entries.resize(length, initial);
        Ok(Self {
            ty,
            entries,
            length: ty.minimum,
        })
    }

    pub fn size(&self) -> u64 {
        self.length
    }

    #[cfg(test)]
    pub fn grow(
        &mut self,
        delta: u64,
        value: ReferenceValue,
        max_entries: usize,
    ) -> Result<Option<u64>, TableAccessError> {
        if !Self::matches(self.ty.element, value) {
            return Err(TableAccessError::TypeMismatch);
        }
        self.grow_validated(delta, value, max_entries)
    }

    pub(crate) fn grow_validated(
        &mut self,
        delta: u64,
        value: ReferenceValue,
        max_entries: usize,
    ) -> Result<Option<u64>, TableAccessError> {
        let old = self.length;
        let Some(length) = old.checked_add(delta) else {
            return Ok(None);
        };
        let bound = if self.ty.is64 {
            u64::MAX
        } else {
            u64::from(u32::MAX)
        };
        if length > self.ty.maximum.unwrap_or(bound) || length > bound {
            return Ok(None);
        }
        let Some(host_length) = usize::try_from(length)
            .ok()
            .filter(|length| *length <= max_entries)
        else {
            return Ok(None);
        };
        let Some(additional) = host_length.checked_sub(self.entries.len()) else {
            return Ok(None);
        };
        if self.entries.try_reserve_exact(additional).is_err() {
            return Ok(None);
        }
        self.entries.resize(host_length, value);
        self.length = length;
        Ok(Some(old))
    }

    fn range(length: usize, start: u64, count: u64) -> Result<Range<usize>, TableAccessError> {
        let end = start
            .checked_add(count)
            .ok_or(TableAccessError::OutOfBounds)?;
        let start = usize::try_from(start).map_err(|_| TableAccessError::OutOfBounds)?;
        let end = usize::try_from(end).map_err(|_| TableAccessError::OutOfBounds)?;
        if end > length {
            return Err(TableAccessError::OutOfBounds);
        }
        Ok(start..end)
    }

    pub fn get(&self, index: u64) -> Result<ReferenceValue, TableAccessError> {
        let index = usize::try_from(index).map_err(|_| TableAccessError::OutOfBounds)?;
        self.entries
            .get(index)
            .copied()
            .ok_or(TableAccessError::OutOfBounds)
    }

    #[cfg(test)]
    pub fn set(&mut self, index: u64, value: ReferenceValue) -> Result<(), TableAccessError> {
        if !Self::matches(self.ty.element, value) {
            return Err(TableAccessError::TypeMismatch);
        }
        self.set_validated(index, value)
    }

    pub(crate) fn set_validated(
        &mut self,
        index: u64,
        value: ReferenceValue,
    ) -> Result<(), TableAccessError> {
        let index = usize::try_from(index).map_err(|_| TableAccessError::OutOfBounds)?;
        *self
            .entries
            .get_mut(index)
            .ok_or(TableAccessError::OutOfBounds)? = value;
        Ok(())
    }

    #[cfg(test)]
    pub fn fill(
        &mut self,
        start: u64,
        value: ReferenceValue,
        length: u64,
    ) -> Result<(), TableAccessError> {
        if !Self::matches(self.ty.element, value) {
            return Err(TableAccessError::TypeMismatch);
        }
        self.fill_validated(start, value, length)
    }

    pub(crate) fn fill_validated(
        &mut self,
        start: u64,
        value: ReferenceValue,
        length: u64,
    ) -> Result<(), TableAccessError> {
        let range = Self::range(self.entries.len(), start, length)?;
        self.entries
            .get_mut(range)
            .ok_or(TableAccessError::OutOfBounds)?
            .fill(value);
        Ok(())
    }

    #[cfg(test)]
    pub fn init(
        &mut self,
        destination: u64,
        source: u32,
        length: u32,
        elements: &[ReferenceValue],
    ) -> Result<(), TableAccessError> {
        let source = Self::range(elements.len(), u64::from(source), u64::from(length))?;
        let source = elements.get(source).ok_or(TableAccessError::OutOfBounds)?;
        if source
            .iter()
            .any(|value| !Self::matches(self.ty.element, *value))
        {
            return Err(TableAccessError::TypeMismatch);
        }
        self.init_validated(destination, 0, length, source)
    }

    pub(crate) fn init_validated(
        &mut self,
        destination: u64,
        source: u32,
        length: u32,
        elements: &[ReferenceValue],
    ) -> Result<(), TableAccessError> {
        let source = Self::range(elements.len(), u64::from(source), u64::from(length))?;
        let destination = Self::range(self.entries.len(), destination, u64::from(length))?;
        let source = elements.get(source).ok_or(TableAccessError::OutOfBounds)?;
        self.entries
            .get_mut(destination)
            .ok_or(TableAccessError::OutOfBounds)?
            .copy_from_slice(source);
        Ok(())
    }

    #[cfg(test)]
    pub fn copy(
        tables: &mut [Self],
        destination_table: usize,
        source_table: usize,
        destination: u64,
        source: u64,
        length: u64,
    ) -> Result<(), TableAccessError> {
        let destination_type = tables
            .get(destination_table)
            .ok_or(TableAccessError::OutOfBounds)?
            .ty
            .element;
        let source_type = tables
            .get(source_table)
            .ok_or(TableAccessError::OutOfBounds)?
            .ty
            .element;
        if destination_type != source_type {
            return Err(TableAccessError::TypeMismatch);
        }
        Self::copy_validated(
            tables,
            destination_table,
            source_table,
            destination,
            source,
            length,
        )
    }

    pub(crate) fn copy_validated(
        tables: &mut [Self],
        destination_table: usize,
        source_table: usize,
        destination: u64,
        source: u64,
        length: u64,
    ) -> Result<(), TableAccessError> {
        if destination_table == source_table {
            let table = tables
                .get_mut(destination_table)
                .ok_or(TableAccessError::OutOfBounds)?;
            let source = Self::range(table.entries.len(), source, length)?;
            let destination = Self::range(table.entries.len(), destination, length)?;
            table.entries.copy_within(source, destination.start);
            return Ok(());
        }
        let (destination_table, source_table) = if destination_table < source_table {
            let (left, right) = tables
                .split_at_mut_checked(source_table)
                .ok_or(TableAccessError::OutOfBounds)?;
            (
                left.get_mut(destination_table)
                    .ok_or(TableAccessError::OutOfBounds)?,
                right.first().ok_or(TableAccessError::OutOfBounds)?,
            )
        } else {
            let (left, right) = tables
                .split_at_mut_checked(destination_table)
                .ok_or(TableAccessError::OutOfBounds)?;
            (
                right.first_mut().ok_or(TableAccessError::OutOfBounds)?,
                left.get(source_table)
                    .ok_or(TableAccessError::OutOfBounds)?,
            )
        };
        let source = Self::range(source_table.entries.len(), source, length)?;
        let destination = Self::range(destination_table.entries.len(), destination, length)?;
        let source = source_table
            .entries
            .get(source)
            .ok_or(TableAccessError::OutOfBounds)?;
        destination_table
            .entries
            .get_mut(destination)
            .ok_or(TableAccessError::OutOfBounds)?
            .copy_from_slice(source);
        Ok(())
    }
}

#[cfg(test)]
mod tests;

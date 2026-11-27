/*!
显式、单次实验独立的记录器；内存记录始终开启，JSONL 持久化按需附加。
*/
use crate::{Event, Level, LoggerError, Stage, Trace};
use std::{
    fs::OpenOptions,
    io::{BufWriter, Write},
    path::Path,
};

impl Trace {
    pub fn memory() -> Self {
        Self {
            events: Vec::new(),
            writer: None,
            next_sequence: 0,
        }
    }

    /**
    新建文件而不是覆盖旧证据；已有目标必须由调用方另选路径。
    */
    pub fn to_jsonl(path: impl AsRef<Path>) -> Result<Self, LoggerError> {
        let file = OpenOptions::new().write(true).create_new(true).open(path)?;
        Ok(Self::to_writer(Box::new(BufWriter::new(file))))
    }

    pub fn to_writer(writer: Box<dyn Write>) -> Self {
        Self {
            events: Vec::new(),
            writer: Some(writer),
            next_sequence: 0,
        }
    }

    pub fn record(
        &mut self,
        level: Level,
        stage: Stage,
        subject: impl Into<String>,
        message: impl Into<String>,
        fields: serde_json::Value,
    ) -> Result<(), LoggerError> {
        if !fields.is_object() {
            return Err(LoggerError::InvalidFields);
        }
        let next = self
            .next_sequence
            .checked_add(1)
            .ok_or(LoggerError::SequenceOverflow)?;
        let event = Event {
            schema_version: 1,
            sequence: self.next_sequence,
            level,
            stage,
            subject: subject.into(),
            message: message.into(),
            fields,
        };
        /*
        先保存内存中的写入意图，持久化失败时调用方仍可导出该事件并报告失败。
        */
        self.events.push(event);
        self.next_sequence = next;
        if let (Some(writer), Some(event)) = (self.writer.as_mut(), self.events.last()) {
            serde_json::to_writer(&mut *writer, event)?;
            writer.write_all(b"\n")?;
            writer.flush()?;
        }
        Ok(())
    }

    pub fn events(&self) -> &[Event] {
        &self.events
    }

    pub fn finish(&mut self) -> Result<(), LoggerError> {
        if let Some(writer) = self.writer.as_mut() {
            writer.flush()?;
        }
        Ok(())
    }
}

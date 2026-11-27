mod cases {
    use crate::{Level, LoggerError, Stage, Trace};
    use std::io::{self, Write};

    #[test]
    fn record_should_preserve_order_and_structured_fields() -> Result<(), LoggerError> {
        let mut trace = Trace::memory();
        trace.record(
            Level::Info,
            Stage::Execution,
            "run",
            "entry returned",
            serde_json::json!({"value":42,"accepted":true}),
        )?;
        trace.record(
            Level::Error,
            Stage::Execution,
            "run",
            "entry trapped",
            serde_json::json!({"code":"OutOfFuel"}),
        )?;
        assert_eq!(
            trace
                .events()
                .iter()
                .map(|e| e.sequence)
                .collect::<Vec<_>>(),
            vec![0, 1]
        );
        assert_eq!(trace.events()[0].fields["value"], 42);
        Ok(())
    }

    #[test]
    fn record_should_reject_unstructured_fields() {
        let mut trace = Trace::memory();
        assert!(matches!(
            trace.record(
                Level::Info,
                Stage::Input,
                "module",
                "invalid fields",
                serde_json::Value::Null
            ),
            Err(LoggerError::InvalidFields)
        ));
    }

    #[test]
    fn record_should_propagate_writer_failure() {
        struct BrokenWriter;
        impl Write for BrokenWriter {
            fn write(&mut self, _: &[u8]) -> io::Result<usize> {
                Err(io::Error::other("injected write failure"))
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        let mut trace = Trace::to_writer(Box::new(BrokenWriter));
        assert!(trace
            .record(
                Level::Info,
                Stage::Execution,
                "run",
                "entry returned",
                serde_json::json!({"value":42})
            )
            .is_err());
        assert_eq!(trace.events().len(), 1);
    }

    #[test]
    fn finish_should_propagate_flush_failure() {
        struct BrokenFlush;
        impl Write for BrokenFlush {
            fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
                Ok(bytes.len())
            }
            fn flush(&mut self) -> io::Result<()> {
                Err(io::Error::other("injected flush failure"))
            }
        }
        let mut trace = Trace::to_writer(Box::new(BrokenFlush));
        assert!(trace.finish().is_err());
    }

    #[test]
    fn jsonl_should_preserve_events_and_refuse_overwrite() -> Result<(), Box<dyn std::error::Error>>
    {
        let path = std::env::temp_dir().join(format!(
            "ngwi-evidence-{}-{}.jsonl",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_nanos()
        ));
        let mut trace = Trace::to_jsonl(&path)?;
        trace.record(
            Level::Info,
            Stage::Input,
            "module",
            "input accepted",
            serde_json::json!({"reason":"validated","source":"quote\"and\nnewline"}),
        )?;
        trace.finish()?;
        let content = std::fs::read_to_string(&path)?;
        let value: serde_json::Value = serde_json::from_str(content.trim())?;
        assert_eq!(value["fields"]["source"], "quote\"and\nnewline");
        assert!(Trace::to_jsonl(&path).is_err());
        std::fs::remove_file(path)?;
        Ok(())
    }
}

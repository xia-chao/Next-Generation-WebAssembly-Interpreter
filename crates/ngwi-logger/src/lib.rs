mod error;
mod logger;
mod types;

pub use error::LoggerError;
pub use types::{Event, Level, Stage, Trace};

#[cfg(test)]
mod tests;

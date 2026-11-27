/*!
命令行功能入口；返回结果与具名错误。
*/
pub mod commands {
    use crate::{
        consts::{DEFAULT_FUEL, ENGINE_SOURCE},
        experiment::sampling,
        input::loading,
        LabError, Outcome, Report, Request,
    };
    use clap::{Parser, Subcommand};
    use std::{
        io::{self, Write},
        path::PathBuf,
        process::ExitCode,
    };

    #[derive(Parser)]
    #[command(version, about = "Pure Wasm reference interpreter functional runner")]
    struct Arguments {
        #[command(subcommand)]
        command: Command,
    }

    #[derive(Subcommand)]
    enum Command {
        Run {
            input: PathBuf,
            #[arg(long, default_value = "run")]
            entry: String,
            #[arg(long = "arg", allow_hyphen_values = true)]
            args: Vec<i32>,
            #[arg(long, default_value_t = DEFAULT_FUEL)]
            fuel: u64,
        },
        Bench {
            input: PathBuf,
            #[arg(long, default_value = "run")]
            entry: String,
            #[arg(long = "arg", allow_hyphen_values = true)]
            args: Vec<i32>,
            #[arg(long, default_value_t = DEFAULT_FUEL)]
            fuel: u64,
            #[arg(long, default_value_t = 20)]
            samples: u32,
            #[arg(long, default_value_t = 3)]
            warmup: u32,
        },
    }

    fn dispatch(command: Command) -> Result<Report, LabError> {
        match command {
            Command::Run {
                input,
                entry,
                args,
                fuel,
            } => {
                let wasm = loading::load(&input)?;
                sampling::execute(&wasm, Request { entry, args, fuel })
            }
            Command::Bench {
                input,
                entry,
                args,
                fuel,
                samples,
                warmup,
            } => {
                let wasm = loading::load(&input)?;
                sampling::benchmark(&wasm, Request { entry, args, fuel }, samples, warmup)
            }
        }
    }

    fn write_result(value: serde_json::Value, code: ExitCode) -> ExitCode {
        let mut output = io::stdout().lock();
        if serde_json::to_writer(&mut output, &value).is_err() || writeln!(output).is_err() {
            eprintln!("failed to write JSON result");
            return ExitCode::FAILURE;
        }
        code
    }

    pub fn run() -> ExitCode {
        let args = Arguments::parse();
        let (value, code) = match dispatch(args.command) {
            Ok(report) => {
                let trapped = report
                    .samples
                    .iter()
                    .any(|s| matches!(s.outcome, Outcome::Trapped { .. }));
                match serde_json::to_value(report) {
                    Ok(value) => (
                        value,
                        if trapped {
                            ExitCode::from(3)
                        } else {
                            ExitCode::SUCCESS
                        },
                    ),
                    Err(error) => (
                        serde_json::json!({"schema_version":2,"observation_mode":"result_only","status":"error","stage":"serialization","engine_source":ENGINE_SOURCE,"message":error.to_string()}),
                        ExitCode::FAILURE,
                    ),
                }
            }
            Err(error) => (
                serde_json::json!({"schema_version":2,"observation_mode":"result_only","status":"error","stage":error.stage(),"engine_source":ENGINE_SOURCE,"message":error.to_string()}),
                ExitCode::FAILURE,
            ),
        };
        write_result(value, code)
    }
}

# NGWI · Next-Generation WebAssembly Interpreter

NGWI is an independent Rust implementation of a WebAssembly Core interpreter. It
uses `wasmparser` for parsing and validation and implements its own decoding and
execution pipeline.

The interpreter handles scalar and SIMD operations, memory32 and memory64, bulk
memory, tables, references, GC, and exceptions. Explicit call frames and a
shared Store support cross-instance calls, shared imports, and identity checks.
The host can set limits on fuel, call depth, stack size, and instance resources.

## Build and run

Install Rust with rustup. The repository pins Rust 1.98.1.

```sh
cargo test --workspace --all-features --locked
cargo run --locked -p ngwi-interpreter --example functional -- corpus/smoke/arithmetic.wat
```

The example invokes the module's exported `run` function. The sample returns
`I32(42)`. Additional integer arguments can follow the input file.

## Workspace

| Crate | Role |
| --- | --- |
| `ngwi-interpreter` | Independent execution engine, resource limits, and examples |
| `ngwi-native` | Experimental native tier for a restricted i32 function subset on macOS/AArch64 |
| `ngwi-lab` | Command-line tools for the Wasmi reference backend |
| `ngwi-logger` | Structured measurement support for experiments |

Interpretation is the default. The register interpreter and native tier are
opt-in experiments. Wasmi is a reference dependency of the lab.

## Reproduce the Core suite

The pinned WebAssembly Core 3.0 corpus is included with its manifest and
[upstream license](corpus/spec-core/LICENSE). This source snapshot completed all 258 files and passed 65,308 test records
with zero failures and zero unsupported records under the suite runner's
resource limits.

```sh
cargo build --locked -p ngwi-interpreter --example conformance --target-dir target
python3 scripts/collect-conformance.py
```

The collector checks each suite file against the manifest and writes a JSON
summary. This verifies the pinned corpus and configuration.

(module (func $f (result i32) i32.const 42) (func (export "run") (param i32) (result i32) return_call $f))

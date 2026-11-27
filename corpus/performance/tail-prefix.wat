(module (func $f (param i32) (result i32) local.get 0 i32.const 1 i32.add) (func (export "run") (param i32) (result i32) i32.const 99 local.get 0 return_call $f))

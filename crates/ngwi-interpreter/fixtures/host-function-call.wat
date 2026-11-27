(module
  (import "env" "add" (func $add (param i32 i32) (result i32)))
  (func (export "run") (result i32)
    i32.const 40 i32.const 2 call $add))

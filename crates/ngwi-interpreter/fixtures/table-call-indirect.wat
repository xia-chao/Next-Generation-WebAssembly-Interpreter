(module
  (type $signature (func (result i32)))
  (table 4 8 funcref)
  (func $target (type $signature) i32.const 42)
  (elem (i32.const 1) func $target)
  (func (export "run") (result i32)
    i32.const 1
    call_indirect (type $signature)))

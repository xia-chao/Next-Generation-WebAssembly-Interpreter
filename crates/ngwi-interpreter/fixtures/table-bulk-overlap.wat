(module
  (type $signature (func (result i32)))
  (table 4 8 funcref)
  (func $first (type $signature) i32.const 41)
  (func $second (type $signature) i32.const 42)
  (elem (i32.const 0) func $first $second)
  (func (export "run") (result i32)
    i32.const 1 i32.const 0 i32.const 2 table.copy
    i32.const 2 call_indirect (type $signature)))

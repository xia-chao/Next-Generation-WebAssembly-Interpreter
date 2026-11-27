(module
  (type $wanted (func (result i32)))
  (type $actual (func (result i64)))
  (table 1 funcref)
  (func $target (type $actual) i64.const 42)
  (elem (i32.const 0) func $target)
  (func (export "run") (result i32)
    i32.const 0 call_indirect (type $wanted)))

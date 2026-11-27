(module
  (type $signature (func (result i32)))
  (table 1 funcref)
  (func (export "run") (result i32)
    i32.const 0 call_indirect (type $signature)))

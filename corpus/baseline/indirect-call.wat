(module
  (type $unary (func (param i32) (result i32)))
  (table 1 funcref)
  (elem (i32.const 0) $square)
  (func $square (type $unary) (param i32) (result i32)
    local.get 0
    local.get 0
    i32.mul)
  (func (export "run") (param i32) (result i32)
    local.get 0
    i32.const 0
    call_indirect (type $unary)))

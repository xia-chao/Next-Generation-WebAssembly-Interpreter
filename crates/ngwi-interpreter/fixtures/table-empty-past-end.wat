(module
  (table 1 funcref)
  (func (export "run") (result i32)
    i32.const 2 ref.null func i32.const 0 table.fill
    i32.const 42))

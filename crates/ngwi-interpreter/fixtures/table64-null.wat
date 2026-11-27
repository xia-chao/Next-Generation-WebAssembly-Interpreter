(module
  (table i64 4 8 funcref)
  (func (export "run") (result i32)
    i64.const 3 table.get ref.is_null))

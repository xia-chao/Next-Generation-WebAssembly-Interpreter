(module
  (table 1 funcref)
  (elem $segment funcref (ref.null func))
  (func (export "run") (result i32)
    elem.drop $segment
    i32.const 1 i32.const 0 i32.const 0 table.init $segment
    i32.const 0 table.get ref.is_null))

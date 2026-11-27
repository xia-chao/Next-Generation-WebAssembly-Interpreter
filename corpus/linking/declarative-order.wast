(module $provider
  (table (export "table") 2 funcref)
  (func (export "run") (result i32)
    i32.const 0 call_indirect (result i32)))
(register "provider" $provider)
(assert_trap
  (module
    (import "provider" "table" (table 2 funcref))
    (func $f (result i32)
      i32.const 1 i32.const 0 i32.const 1 table.init $later
      i32.const 1 call_indirect (result i32))
    (func $g (result i32) i32.const 42)
    (elem (i32.const 0) func $f)
    (elem (i32.const 2) func $g)
    (elem $later declare func $g))
  "out of bounds table access")
(assert_return (invoke $provider "run") (i32.const 42))

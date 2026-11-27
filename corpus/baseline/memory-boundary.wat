(module
  (memory 1 1)
  (func (export "run") (result i32)
    i32.const 65532
    i32.const 42
    i32.store
    i32.const 65532
    i32.load))

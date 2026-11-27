(module
  (func (export "run") (result i32)
    (loop $repeat
      br $repeat)
    i32.const 0))

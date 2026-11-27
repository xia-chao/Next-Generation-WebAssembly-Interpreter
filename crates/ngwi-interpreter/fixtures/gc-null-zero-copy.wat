(module
  (type $a (array (mut i32)))
  (func (export "run") (result i32)
    ref.null $a i32.const 0 ref.null $a i32.const 0 i32.const 0 array.copy $a $a
    i32.const 42))

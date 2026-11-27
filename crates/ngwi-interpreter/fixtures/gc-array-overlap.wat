(module
  (type $a (array (mut i16)))
  (func (export "run") (result i32) (local $array (ref $a))
    i32.const 1 i32.const 2 i32.const 3 i32.const 4 array.new_fixed $a 4 local.set $array
    local.get $array i32.const 1 local.get $array i32.const 0 i32.const 3 array.copy $a $a
    local.get $array i32.const 3 array.get_u $a))

(module
  (type $a (array (mut i16)))
  (data $data "\2a\00")
  (func (export "run") (result i32) (local $array (ref null $a))
    i32.const 2 array.new_default $a local.set $array
    local.get $array i32.const 1 i32.const 0 i32.const 1 array.init_data $a $data
    local.get $array i32.const 1 array.get_u $a))

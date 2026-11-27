(module
  (type $a (array i16))
  (data $data "\ff\ff\2a\00")
  (func (export "run") (result i32)
    i32.const 0 i32.const 2 array.new_data $a $data
    i32.const 1 array.get_u $a))

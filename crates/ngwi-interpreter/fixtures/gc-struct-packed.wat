(module
  (type $s (struct (field i8)))
  (func (export "run") (result i32)
    i32.const 255 struct.new $s struct.get_s $s 0))

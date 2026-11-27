(module
  (type $s (struct (field i32)))
  (func (export "run") (result i32) (local $s (ref null $s))
    i32.const 42 struct.new $s local.tee $s
    extern.convert_any any.convert_extern
    ref.cast (ref $s)
    local.get $s ref.eq))

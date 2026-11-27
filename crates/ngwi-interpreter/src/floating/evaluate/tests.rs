/*!
浮点规范边界的独立验证；位模式用于区分有符号零与舍入结果。
*/
mod cases {
    use crate::floating::operations::{binary, convert, unary};
    use crate::{
        floating_error::FloatingError,
        floating_types::{FloatBinary, FloatUnary, NumericConversion},
        Trap, Value,
    };

    fn f32_bits(value: Value) -> Result<u32, Box<dyn std::error::Error>> {
        match value {
            Value::F32(v) => Ok(v.to_bits()),
            _ => Err("expected f32".into()),
        }
    }
    fn f64_bits(value: Value) -> Result<u64, Box<dyn std::error::Error>> {
        match value {
            Value::F64(v) => Ok(v.to_bits()),
            _ => Err("expected f64".into()),
        }
    }
    #[test]
    fn zeros_nan_and_rounding_follow_scalar_semantics() -> Result<(), Box<dyn std::error::Error>> {
        assert_eq!(
            f32_bits(binary(FloatBinary::Min, Value::F32(0.0), Value::F32(-0.0))?)?,
            0x8000_0000
        );
        assert_eq!(
            f64_bits(binary(FloatBinary::Max, Value::F64(-0.0), Value::F64(0.0))?)?,
            0
        );
        assert_eq!(
            f32_bits(unary(FloatUnary::Nearest, Value::F32(-0.5))?)?,
            0x8000_0000
        );
        assert_eq!(
            f64_bits(unary(FloatUnary::Nearest, Value::F64(2.5))?)?,
            2.0_f64.to_bits()
        );
        assert_eq!(
            binary(FloatBinary::Eq, Value::F64(f64::NAN), Value::F64(f64::NAN))?,
            Value::I32(0)
        );
        assert_eq!(
            binary(FloatBinary::Ne, Value::F32(f32::NAN), Value::F32(1.0))?,
            Value::I32(1)
        );
        let Value::F32(nan) = binary(FloatBinary::Min, Value::F32(f32::NAN), Value::F32(1.0))?
        else {
            return Err("expected f32".into());
        };
        assert!(nan.is_nan());
        Ok(())
    }
    #[test]
    fn integer_truncation_distinguishes_nan_overflow_and_negative_fraction(
    ) -> Result<(), Box<dyn std::error::Error>> {
        assert_eq!(
            convert(NumericConversion::I32TruncF64S, Value::F64(f64::NAN)),
            Err(FloatingError::Trap(Trap::InvalidConversionToInteger))
        );
        assert_eq!(
            convert(NumericConversion::I32TruncF64S, Value::F64(2147483648.0)),
            Err(FloatingError::Trap(Trap::IntegerOverflow))
        );
        assert_eq!(
            convert(NumericConversion::I32TruncF64S, Value::F64(-2147483648.9))?,
            Value::I32(i32::MIN)
        );
        assert_eq!(
            convert(NumericConversion::I64TruncF64U, Value::F64(-0.9))?,
            Value::I64(0)
        );
        assert_eq!(
            convert(NumericConversion::I64TruncF64U, Value::F64(-1.0)),
            Err(FloatingError::Trap(Trap::IntegerOverflow))
        );
        assert_eq!(
            convert(
                NumericConversion::I64TruncF64S,
                Value::F64(-9223372036854775808.0)
            )?,
            Value::I64(i64::MIN)
        );
        assert_eq!(
            convert(
                NumericConversion::I64TruncF64S,
                Value::F64(9223372036854775808.0)
            ),
            Err(FloatingError::Trap(Trap::IntegerOverflow))
        );
        assert_eq!(
            convert(
                NumericConversion::I64TruncF64U,
                Value::F64(18446744073709551616.0)
            ),
            Err(FloatingError::Trap(Trap::IntegerOverflow))
        );
        Ok(())
    }
    #[test]
    fn saturating_conversion_clamps_signed_unsigned_and_nan(
    ) -> Result<(), Box<dyn std::error::Error>> {
        assert_eq!(
            convert(
                NumericConversion::I32TruncSatF64S,
                Value::F64(f64::INFINITY)
            )?,
            Value::I32(i32::MAX)
        );
        assert_eq!(
            convert(
                NumericConversion::I32TruncSatF64S,
                Value::F64(f64::NEG_INFINITY)
            )?,
            Value::I32(i32::MIN)
        );
        assert_eq!(
            convert(
                NumericConversion::I64TruncSatF64U,
                Value::F64(f64::INFINITY)
            )?,
            Value::I64(-1)
        );
        assert_eq!(
            convert(
                NumericConversion::I64TruncSatF64U,
                Value::F64(f64::NEG_INFINITY)
            )?,
            Value::I64(0)
        );
        assert_eq!(
            convert(NumericConversion::I64TruncSatF64S, Value::F64(f64::NAN))?,
            Value::I64(0)
        );
        Ok(())
    }
    #[test]
    fn integer_float_conversion_rounds_directly_to_target_precision(
    ) -> Result<(), Box<dyn std::error::Error>> {
        assert_eq!(
            f32_bits(convert(
                NumericConversion::F32ConvertI64U,
                Value::I64(16777217)
            )?)?,
            16777216.0_f32.to_bits()
        );
        assert_eq!(
            f32_bits(convert(
                NumericConversion::F32ConvertI64U,
                Value::I64(16777219)
            )?)?,
            16777220.0_f32.to_bits()
        );
        assert_eq!(
            f32_bits(convert(
                NumericConversion::F32ConvertI64U,
                Value::I64((1_i64 << 62) + (1_i64 << 38) + 1)
            )?)?,
            0x5e80_0001
        );
        assert_eq!(
            f32_bits(convert(NumericConversion::F32ConvertI64U, Value::I64(-1))?)?,
            0x5f80_0000
        );
        assert_eq!(
            f64_bits(convert(NumericConversion::F64ConvertI64U, Value::I64(-1))?)?,
            0x43f0_0000_0000_0000
        );
        assert_eq!(
            f64_bits(convert(
                NumericConversion::F64ConvertI64S,
                Value::I64(i64::MIN)
            )?)?,
            0xc3e0_0000_0000_0000
        );
        Ok(())
    }
    #[test]
    fn demotion_handles_subnormals_ties_overflow_and_signed_zero(
    ) -> Result<(), Box<dyn std::error::Error>> {
        for (input, expected) in [
            (-0.0, 0x8000_0000),
            (2.0_f64.powi(-149), 1),
            (2.0_f64.powi(-150), 0),
            (3.0 * 2.0_f64.powi(-150), 2),
            (f64::from(f32::MAX), 0x7f7f_ffff),
            (f64::MAX, 0x7f80_0000),
        ] {
            assert_eq!(
                f32_bits(convert(NumericConversion::F32DemoteF64, Value::F64(input))?)?,
                expected
            );
        }
        assert_eq!(
            f32_bits(convert(
                NumericConversion::F32DemoteF64,
                Value::F64(2.0_f64.powi(-126) - 2.0_f64.powi(-150))
            )?)?,
            0x0080_0000
        );
        Ok(())
    }
    #[test]
    fn reinterpretation_preserves_nan_payload_bits() -> Result<(), Box<dyn std::error::Error>> {
        assert_eq!(
            f32_bits(convert(
                NumericConversion::F32ReinterpretI32,
                Value::I32(i32::from_ne_bytes(0xffa0_0001_u32.to_ne_bytes()))
            )?)?,
            0xffa0_0001
        );
        assert_eq!(
            convert(
                NumericConversion::I64ReinterpretF64,
                Value::F64(f64::from_bits(0xfff0_0000_0000_0001))
            )?,
            Value::I64(i64::from_ne_bytes(0xfff0_0000_0000_0001_u64.to_ne_bytes()))
        );
        Ok(())
    }
}

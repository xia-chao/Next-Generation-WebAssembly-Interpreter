/*!
逐条执行整数指令及位宽边界，记录返回值和精确陷阱身份；期望不调用生产算法计算。
*/
mod cases {
    use crate::{InterpreterError as Error, Limits, Module};
    use std::fmt::Write;

    #[test]
    fn integers_should_follow_width_signedness_and_trap_rules(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let cases: serde_json::Value = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../corpus/integer/cases.json"
        )))?;
        let limits = Limits {
            fuel: 2000,
            max_call_depth: 64,
            max_stack_values: 1024,
        };
        let mut actual = String::with_capacity(128);
        for case in cases.as_array().ok_or("expected case list")? {
            let name = case["name"].as_str().ok_or("expected name")?;
            let source = case["wat"].as_str().ok_or("expected WAT")?;
            let module = Module::load(&wat::parse_str(source)?)?;
            actual.clear();
            match module.invoke("run", &[], limits) {
                Ok(values) => {
                    write!(actual, "{values:?}")?;
                    assert_eq!(
                        actual,
                        case["expected"].as_str().ok_or("expected results")?,
                        "case: {name}"
                    );
                }
                Err(Error::Trap {
                    kind,
                    function,
                    offset,
                }) => {
                    write!(actual, "{kind:?}")?;
                    assert_eq!(
                        actual,
                        case["expected_trap"].as_str().ok_or("expected trap")?,
                        "case: {name}"
                    );
                    assert_eq!(function, 0);
                    assert!(offset > 8);
                }
                Err(error) => return Err(error.into()),
            }
            println!(
                "{}",
                serde_json::json!({"case":name,"engine":"ngwi-interpreter","actual":actual})
            );
        }
        Ok(())
    }
}

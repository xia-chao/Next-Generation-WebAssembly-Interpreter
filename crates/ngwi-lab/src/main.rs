/*!
二进制薄入口；诊断和执行交给库，退出码保留失败与 trap 的区别。
*/
/*
lib 与 bin 共享 package 依赖；依赖由库使用，入口显式声明该边界。
*/
use {clap as _, serde as _, serde_json as _, sha2 as _, thiserror as _, wasmi as _, wat as _};

fn main() -> std::process::ExitCode {
    ngwi_lab::run()
}

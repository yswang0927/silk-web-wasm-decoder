use std::env;
use std::fs;
use std::path::PathBuf;

fn main() {
    let silk_dir = PathBuf::from("csrc/silk/src");
    let silk_inc = PathBuf::from("csrc/silk/interface");

    if !silk_dir.exists() {
        panic!("未找到 SILK 源码，请先运行 ./build.sh 拉取 csrc/silk");
    }

    let mut build = cc::Build::new();
    build
        .include(&silk_inc)
        .include(&silk_dir)
        .opt_level(3)
        .warnings(false);

    // 针对 wasm32-unknown-unknown 指定 clang 与 sysroot（用于提供 stdint.h/string.h 头文件）
    let target = env::var("TARGET").unwrap_or_default();
    if target == "wasm32-unknown-unknown" {
        if let Ok(wasi_sdk) = env::var("WASI_SDK_PATH") {
            let clang = PathBuf::from(&wasi_sdk).join("bin/clang");
            let sysroot = PathBuf::from(&wasi_sdk).join("share/wasi-sysroot");
            build
                .compiler(clang)
                .flag("--target=wasm32-unknown-unknown")
                .flag(format!("--sysroot={}", sysroot.display()));
        } else {
            build
                .compiler("clang")
                .include("csrc/wasm_shim")
                .flag("--target=wasm32-unknown-unknown");
        }
    }

    // 收集 SILK 核心库 .c 文件，排除可能混入的 CLI 入口文件
    for entry in fs::read_dir(&silk_dir).expect("读取 csrc/silk/src 失败") {
        let path = entry.unwrap().path();
        if path.extension().and_then(|s| s.to_str()) == Some("c") {
            let file_name = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
            if file_name.eq_ignore_ascii_case("Decoder.c") || file_name.eq_ignore_ascii_case("Encoder.c") {
                continue;
            }
            build.file(path);
        }
    }

    build.compile("silk_v3");

    println!("cargo:rerun-if-changed=csrc/silk");
    println!("cargo:rerun-if-changed=build.rs");
}

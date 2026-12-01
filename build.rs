use std::env;
use std::fs;
use std::path::PathBuf;

const WASM_TARGET: &str = "wasm32-unknown-unknown";

fn configure_wasm(build: &mut cc::Build, target: &str) {
    if target != WASM_TARGET {
        return;
    }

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

fn add_c_sources(build: &mut cc::Build, dir: &PathBuf, skip: &[&str]) {
    for entry in fs::read_dir(dir).unwrap_or_else(|e| panic!("读取 {} 失败: {}", dir.display(), e)) {
        let path = entry.unwrap().path();
        if path.extension().and_then(|s| s.to_str()) != Some("c") {
            continue;
        }

        let file_name = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
        if skip.iter().any(|s| file_name.eq_ignore_ascii_case(s)) {
            continue;
        }

        build.file(path);
    }
}

fn main() {
    let target = env::var("TARGET").unwrap_or_default();

    let silk_dir = PathBuf::from("csrc/silk/src");
    let silk_inc = PathBuf::from("csrc/silk/interface");

    if !silk_dir.exists() {
        panic!("未找到 SILK 源码，请先运行 ./build.sh 拉取 csrc/silk");
    }

    let mut silk = cc::Build::new();
    silk.include(&silk_inc)
        .include(&silk_dir)
        .opt_level(3)
        .warnings(false);
    configure_wasm(&mut silk, &target);
    add_c_sources(&mut silk, &silk_dir, &["Decoder.c", "Encoder.c"]);
    silk.compile("silk_v3");

    let lame_dir = PathBuf::from("csrc/libmp3lame");
    let lame_inc = PathBuf::from("csrc/include");

    if !lame_dir.exists() {
        panic!("未找到 libmp3lame 源码，请确认 csrc/include 与 csrc/libmp3lame 已放置");
    }

    let mut lame = cc::Build::new();
    lame.include(&lame_inc)
        .include(&lame_dir)
        .define("STDC_HEADERS", None)
        .define("HAVE_STRCHR", None)
        .define("HAVE_MEMCPY", None)
        .define("HAVE_STDINT_H", None)
        .opt_level(3)
        .warnings(false);

    if target != WASM_TARGET {
        lame.define("HAVE_ERRNO_H", None)
            .define("HAVE_FCNTL_H", None)
            .define("HAVE_INTTYPES_H", None);
    }

    configure_wasm(&mut lame, &target);
    add_c_sources(&mut lame, &lame_dir, &["mpglib_interface.c"]);
    if target == WASM_TARGET {
        lame.file("csrc/wasm_shim/runtime.c");
    }
    lame.compile("mp3lame");

    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=csrc/silk");
    println!("cargo:rerun-if-changed=csrc/include");
    println!("cargo:rerun-if-changed=csrc/libmp3lame");
    println!("cargo:rerun-if-changed=csrc/wasm_shim");
}

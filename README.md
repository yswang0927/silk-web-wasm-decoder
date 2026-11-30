# silk-web-wasm-decoder

基于 **Rust + SILK v3 C SDK** 编译的轻量级 WebAssembly 模块，用于在浏览器端将 `.silk`（含微信/QQ 魔改头）即时解码为 `.wav` 并通过原生 `<audio>` 播放。

## Ubuntu 编译步骤

### 1. 安装基础依赖
```bash
sudo apt update
sudo apt install -y git clang lld python3
```

### 2. 安装 Rust WASM 工具链
```bash
rustup target add wasm32-unknown-unknown
cargo install wasm-pack
```

### 3. 一键拉取 SILK 源码、编译并启动测试页
```bash
chmod +x build.sh
./build.sh
```

### 4. 安装  wasm-bindgen 安装到 `~/.cargo/bin` 下一劳永逸

```shell
# 每次执行 build.sh 都会提示： Installing wasm-bindgen...
VER=$(awk '/name = "wasm-bindgen"/{getline; gsub(/"/, "", $3); print $3; exit}' Cargo.lock)
cargo install -f wasm-bindgen-cli --version "$VER"
```

### 5. 使用方式参见 `www/index.html`


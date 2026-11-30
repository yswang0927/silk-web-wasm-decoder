#!/usr/bin/env bash
set -euo pipefail

# 1. 拉取开源 SILK v3 C SDK 源码（仅保留 silk 目录）
if [ ! -d "csrc/silk/src" ]; then
    echo ">>> 正在拉取 SILK v3 C 源码..."
    mkdir -p csrc
    git clone --depth 1 https://github.com/kn007/silk-v3-decoder.git csrc/tmp_repo
    mv csrc/tmp_repo/silk csrc/silk
    rm -rf csrc/tmp_repo
fi

# 2. 编译为 Web 可直接 import 的 ES Module WASM 包，输出至 www/pkg
echo ">>> 正在编译 Rust + SILK -> WASM..."
wasm-pack build --target web --release --out-dir www/pkg

echo ">>> 编译完成！WASM 产物体积："
ls -lh www/pkg/silk_wasm_bg.wasm

# 3. 启动本地静态服务器测试
echo ">>> 请在浏览器打开: http://localhost:8080"
cd www && python3 -m http.server 8080

# silk-web-wasm-decoder

基于 **Rust + SILK v3 C SDK + LAME (`libmp3lame`)** 编译的轻量级 WebAssembly / JNI 模块，用于在浏览器端与 Java 端将 `.silk`（含微信/QQ 魔改头）即时解码为 `.wav` 或转码为 `.mp3`。

## Ubuntu 编译步骤

### 1. 安装基础依赖
```bash
sudo apt update
sudo apt install -y git clang lld python3

# 安装交叉编译环境
sudo apt install -y gcc-aarch64-linux-gnu
rustup target add aarch64-unknown-linux-gnu
# Windows x86_64
rustup target add x86_64-pc-windows-gnu
# macOS
rustup target add x86_64-apple-darwin aarch64-apple-darwin

# python安装zig（Windows、macOS 及 Linux glibc 2.17 兼容编译需要）
pip install ziglang
cargo install cargo-zigbuild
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

### 6. Example

```js
import init, { silk_to_wav, silk_to_mp3 } from './pkg/silk_wasm.js';

let wasmReadyPromise = null;

function ensureWasmReady() {
  if (!wasmReadyPromise) {
    wasmReadyPromise = init();
  }
  return wasmReadyPromise;
}

/**
 * 从 HTTP URL（支持 302 跳转）加载 .silk 并转为可播放的 Blob URL
 * @param {string} url - .silk 文件地址或 302 接口地址
 * @param {number} sampleRate - 采样率，微信/QQ 默认 24000
 * @param {'wav' | 'mp3'} format - 输出格式，支持 wav 或 mp3
 * @param {number} bitrateKbps - MP3 码率（kbps），传 0 时默认 64
 * @returns {Promise<string>} 可直接赋给 <audio src="..."> 的 ObjectURL
 */
export async function fetchSilkToBlobUrl(
  url,
  sampleRate = 24000,
  format = 'wav',
  bitrateKbps = 64
) {
  await ensureWasmReady();

  const res = await fetch(url, {
    method: 'GET',
    redirect: 'follow', // 默认即为 follow，自动追踪 302
    // 如果首跳接口需要携带 Cookie 鉴权，打开下面这行：
    // credentials: 'include',
  });

  if (!res.ok) {
    throw new Error(`HTTP 请求失败: ${res.status} ${res.statusText}`);
  }

  const arrayBuffer = await res.arrayBuffer();
  const silkBytes = new Uint8Array(arrayBuffer);

  // 调用 WASM 解码为 WAV 或转码为 MP3
  const isMp3 = format === 'mp3';
  const outBytes = isMp3
    ? silk_to_mp3(silkBytes, sampleRate, bitrateKbps)
    : silk_to_wav(silkBytes, sampleRate);

  const blob = new Blob([outBytes], { type: isMp3 ? 'audio/mpeg' : 'audio/wav' });
  return URL.createObjectURL(blob);
}
```

在页面中使用（注意播放结束或组件卸载时调用 URL.revokeObjectURL 释放内存）：

```js
const audio = document.getElementById('audioPlayer');
const blobUrl = await fetchSilkToBlobUrl('https://api.example.com/voice/123', 24000, 'mp3', 64);
audio.src = blobUrl;
audio.play();
```

### 7. 编译 `.so`, `.dll`, `.dylib` native库，用于java集成

```shell
./build-native.sh all             -- 编译所有平台
./build-native.sh linux           -- 编译linux-x64平台
./build-native.sh linux-aarch64   -- 编译linux-aarch64平台
./build-native.sh mac             -- 编译mac-intell平台
./build-native.sh mac-aarch64     -- 编译mac-silicon平台
./build-native.sh win             -- 编译windows-x86平台
```

将当前提供的 `java/org/silkdecoder/SilkDecoder.java` 编译为内含 `native` 库的jar包：

```shell
# 1.先执行 `build-native.sh` 编译出 native 库
./build-native.sh all

# 2. 编译 java 代码
javac -d java/classes java/org/silkdecoder/SilkDecoder.java

# 3. 打包为 jar 包
jar cfm silkdecoder.jar MANIFEST.MF -C java/classes .

# 4. 命令行运行（支持输出 .wav 或 .mp3）
java -jar silkdecoder.jar input.silk output.wav 24000
java -jar silkdecoder.jar input.silk output.mp3 24000 64
```

Java 代码中可直接调用：

```java
byte[] wavBytes = SilkDecoder.silkToWav(silkBytes, 24000);
byte[] mp3Bytes = SilkDecoder.silkToMp3(silkBytes, 24000, 64);
```
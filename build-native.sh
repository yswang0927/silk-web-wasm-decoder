#!/usr/bin/env bash
set -euo pipefail

PROFILE="${PROFILE:-release-native}"
LINUX_GLIBC_VERSION="${LINUX_GLIBC_VERSION:-2.17}"

usage() {
    cat <<EOF
用法: $0 [平台参数]

平台参数:
  linux              Linux x86_64（本机，默认）
  linux-aarch64      Linux aarch64（使用 gcc-aarch64-linux-gnu）
  win                Windows x86_64（Windows 主机本机 MSVC / 其他主机 cargo-zigbuild）
  注意: Windows aarch64 未内置；aarch64-pc-windows-gnu 不是有效 Rust target
  mac                macOS x86_64（macOS 主机本机 / 其他主机 cargo-zigbuild）
  mac-aarch64        macOS aarch64（macOS 主机本机 / 其他主机 cargo-zigbuild）
  all                构建以上全部平台，单个失败会继续

别名: native / amd64 / arm / arm64 / windows / darwin / mac-arm 等也可识别

环境变量:
  PROFILE              构建 profile，默认 release-native
  LINUX_GLIBC_VERSION  Linux 目标 glibc 版本，默认 2.17（兼容 CentOS 7+ / Ubuntu 20+）；设为空字符串则使用本机 gcc
  SDKROOT              macOS SDK 路径（非 macOS 主机交叉编译时必须）
  ZIG                  zig 可执行文件路径；未设置时会自动尝试 PATH 和 pip 包 ziglang

产物目录:
  java/classes/native/<平台>/<库文件>
EOF
}

require_target() {
    local target="$1"
    if ! rustup target list --installed | grep -Fxq "$target"; then
        echo ">>> 缺少 Rust target: $target；请先执行: rustup target add $target" >&2
        return 1
    fi
}

find_zig() {
    if [ -n "${ZIG:-}" ] && [ -x "$ZIG" ]; then
        echo "$ZIG"
        return 0
    fi

    if command -v zig >/dev/null 2>&1; then
        command -v zig
        return 0
    fi

    local py zig_path
    for py in python3 python; do
        if command -v "$py" >/dev/null 2>&1; then
            zig_path="$("$py" -c 'import ziglang; print(ziglang.zig_exe())' 2>/dev/null || true)"
            if [ -z "$zig_path" ] || [ ! -x "$zig_path" ]; then
                zig_path="$("$py" -c 'import ziglang, os; print(os.path.join(os.path.dirname(ziglang.__file__), "zig"))' 2>/dev/null || true)"
            fi
            if [ -n "$zig_path" ] && [ -x "$zig_path" ]; then
                echo "$zig_path"
                return 0
            fi
        fi
    done

    return 1
}

require_zig() {
    if ! command -v cargo-zigbuild >/dev/null 2>&1; then
        echo ">>> 缺少 cargo-zigbuild；请先执行: cargo install cargo-zigbuild" >&2
        return 1
    fi

    local zig_bin
    zig_bin="$(find_zig || true)"
    if [ -z "$zig_bin" ]; then
        echo ">>> 缺少 zig；请安装 zig，或 pip install ziglang，或设置 ZIG=zig路径" >&2
        echo ">>> 若用 pip 安装，脚本会自动尝试从当前 Python 环境的 ziglang 包定位" >&2
        return 1
    fi

    export ZIG="$zig_bin"
    zig_dir="$(dirname "$zig_bin")"
    case ":$PATH:" in
        *":$zig_dir:"*) ;;
        *) export PATH="$zig_dir:$PATH" ;;
    esac
}

build_one() {
    local arg="$1"
    local key target zig_target os arch lib use_zig src out_dir
    zig_target=""

    case "$arg" in
        linux|linux-x86_64|x86_64-linux|native|amd64)
            key="linux-x86_64"; target="x86_64-unknown-linux-gnu"; os="linux"; arch="x86_64"
            lib="libsilk_wasm.so"; use_zig=0 ;;
        linux-aarch64|linux-arm64|aarch64-linux|arm64-linux|arm64|arm)
            key="linux-aarch64"; target="aarch64-unknown-linux-gnu"; os="linux"; arch="aarch64"
            lib="libsilk_wasm.so"; use_zig=0 ;;
        win|windows|win-x86_64|windows-x86_64)
            key="windows-x86_64"; target="x86_64-pc-windows-gnu"; os="windows"; arch="x86_64"
            lib="silk_wasm.dll"; use_zig=1 ;;
        mac|darwin|mac-x86_64|darwin-x86_64)
            key="darwin-x86_64"; target="x86_64-apple-darwin"; os="darwin"; arch="x86_64"
            lib="libsilk_wasm.dylib"; use_zig=1 ;;
        mac-aarch64|mac-arm|mac-arm64|darwin-aarch64|darwin-arm64)
            key="darwin-aarch64"; target="aarch64-apple-darwin"; os="darwin"; arch="aarch64"
            lib="libsilk_wasm.dylib"; use_zig=1 ;;
        *)
            echo ">>> 未知平台参数: $arg" >&2
            usage >&2
            return 1 ;;
    esac

    local host_os
    host_os="$(uname -s)"

    if [ "$os" = "linux" ] && [ -n "$LINUX_GLIBC_VERSION" ]; then
        use_zig=1
        zig_target="${target}.${LINUX_GLIBC_VERSION}"
    elif [ "$key" = "linux-x86_64" ] && [ "$host_os" = "Linux" ]; then
        target=""
    fi

    if [ "$os" = "windows" ]; then
        case "$host_os" in
            MINGW*|MSYS*|CYGWIN*)
                target=""
                use_zig=0
                ;;
        esac
    fi

    if [ "$os" = "darwin" ] && [ "$host_os" = "Darwin" ]; then
        use_zig=0
    fi

    echo ">>> 构建平台: $key"

    if [ -n "$target" ]; then
        if ! require_target "$target"; then
            return 1
        fi
    fi

    if [ "$use_zig" -eq 1 ]; then
        if ! require_zig; then
            return 1
        fi
        if [ "$os" = "darwin" ] && [ "$(uname -s)" != "Darwin" ] && [ -z "${SDKROOT:-}" ]; then
            echo ">>> 警告: 非 macOS 主机交叉编译 macOS 需要 macOS SDK，请设置 SDKROOT" >&2
        fi
    fi

    if [ -n "$target" ]; then
        if [ "$use_zig" -eq 1 ]; then
            cargo zigbuild --profile "$PROFILE" --target "${zig_target:-$target}"
        else
            case "$target" in
                aarch64-unknown-linux-gnu)
                    export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER="${CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER:-aarch64-linux-gnu-gcc}"
                    export CC_aarch64_unknown_linux_gnu="${CC_aarch64_unknown_linux_gnu:-aarch64-linux-gnu-gcc}"
                    export AR_aarch64_unknown_linux_gnu="${AR_aarch64_unknown_linux_gnu:-aarch64-linux-gnu-ar}"
                    ;;
            esac
            cargo build --profile "$PROFILE" --target "$target"
        fi
        src="target/$target/$PROFILE/$lib"
    else
        cargo build --profile "$PROFILE"
        src="target/$PROFILE/$lib"
    fi

    if [ ! -f "$src" ]; then
        echo ">>> 找不到编译产物: $src" >&2
        return 1
    fi

    out_dir="java/classes/native/$key"
    mkdir -p "$out_dir"
    cp "$src" "$out_dir/$lib"
    echo ">>> 已生成: $out_dir/$lib"
}

case "${1:-linux}" in
    -h|--help)
        usage
        ;;
    all)
        failed=0
        for p in linux linux-aarch64 win mac mac-aarch64; do
            if ! build_one "$p"; then
                echo ">>> $p 构建失败，继续下一个平台..." >&2
                failed=1
            fi
        done
        if [ "$failed" -ne 0 ]; then
            echo ">>> 部分平台构建失败" >&2
            exit 1
        fi
        ;;
    *)
        build_one "$1"
        ;;
esac

echo ">>> 完成。打包 jar:"
echo "    javac -d java/classes java/org/silkdecoder/SilkDecoder.java"
echo "    jar cfm silkdecoder.jar MANIFEST.MF -C java/classes ."

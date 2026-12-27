#!/usr/bin/env bash
# =====================================================================
# 01-cross-build.sh —— 在 WSL Ubuntu (x86_64) 交叉编译 aarch64 版
# 用法：wsl bash <仓库根>/deploy/pi4/01-cross-build.sh（脚本自定位仓库根，任意放置均可）
# 产物：ch347-toolbox/release-pi4/{ch347-toolbox, libch347.so, assets/}
# =====================================================================
set -euo pipefail

# 仓库根 = 本脚本上两级目录
REPO="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
SRC=${SRC:-$HOME/build/ch347-toolbox}          # WSL 内的源码副本（drvfs /mnt/* 上编译极慢）
OUT=$REPO/ch347-toolbox/release-pi4
DRIVER_LIB=$REPO/Driver/CH341PAR_LINUX/CH341PAR_LINUX/lib/aarch64/dynamic/libch347.so

[ -d "$SRC/src-tauri" ] || { echo "源码不存在: $SRC（先同步: rsync -a --delete \"$REPO/ch347-toolbox/\" ~/build/ch347-toolbox/ --exclude node_modules --exclude src-tauri/target）"; exit 1; }

# ---- 交叉工具链环境（对应一次性安装见文件头注释）----
export PKG_CONFIG_LIBDIR=/usr/lib/aarch64-linux-gnu/pkgconfig:/usr/share/pkgconfig
export PKG_CONFIG_PATH=/usr/lib/aarch64-linux-gnu/pkgconfig:/usr/share/pkgconfig
export PKG_CONFIG_SYSROOT_DIR=/
export PKG_CONFIG_ALLOW_CROSS=1
export CC_aarch64_unknown_linux_gnu=aarch64-linux-gnu-gcc
export CXX_aarch64_unknown_linux_gnu=aarch64-linux-gnu-g++
export AR_aarch64_unknown_linux_gnu=aarch64-linux-gnu-ar
export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=aarch64-linux-gnu-gcc

source "$HOME/.cargo/env"
rustup target add aarch64-unknown-linux-gnu
mkdir -p "$SRC/src-tauri/.cargo"
printf '[target.aarch64-unknown-linux-gnu]\nlinker = "aarch64-linux-gnu-gcc"\n' \
  > "$SRC/src-tauri/.cargo/config.toml"

cd "$SRC/src-tauri"
cargo build --release --target aarch64-unknown-linux-gnu

BIN=target/aarch64-unknown-linux-gnu/release/ch347-toolbox
file "$BIN" | grep -q aarch64 || { echo "产物不是 aarch64"; exit 1; }

mkdir -p "$OUT/assets/lcd"
cp "$BIN" "$OUT/"
cp "$DRIVER_LIB" "$OUT/libch347.so"
cp "$SRC/assets/lcd/"*.png "$OUT/assets/lcd/"
echo "== 交付 $OUT =="; ls -la "$OUT"

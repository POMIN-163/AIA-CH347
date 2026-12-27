# 树莓派 4 部署指南（AIA-CH347 Toolbox）

> 实测环境：Raspberry Pi 4（2GB）· Raspberry Pi OS / Debian 13 trixie · 内核 6.18.50+rpt-rpi-v8 · aarch64。
> 2026-12-05 首次交付并在实机（CH347F + 扩展桥 + AHT20）全链路验证通过；重刷系统后按本文恢复，webkit 依赖重装约 20 分钟、其余步骤 1~2 分钟。

## 总览

```
┌─ 构建侧（任意 x86_64 Linux/WSL2）─────────────┐   ┌─ 树莓派 4（IP=<PI_IP>）────────────────────┐
│ 01-cross-build.sh                            │   │ 02-pi-setup.sh                            │
│   WSL multiarm64 交叉编译 → release-pi4/      │ → │   内核驱动 ch34x_pis + udev + webkit 库    │
│   （aarch64 二进制 + 官方 .so + LCD 资源）      │   │ 03-pi-deploy.sh → ~/toolbox/              │
│                                              │   │ 04-pi-verify.sh：实机 9 项闭环验证         │
└──────────────────────────────────────────────┘   └───────────────────────────────────────────┘
```

四个脚本都在**构建侧（WSL）**运行，sshpass 经 SSH 操作树莓派，无需在 Pi 上手工敲命令。

## 快速部署（重刷系统后从零恢复）

```bash
# 在 Windows 的 WSL Ubuntu 中：
# 在 WSL 中，于仓库根目录（deploy/ 的上两级）执行：
PI_HOST=<PI_IP> bash deploy/pi4/02-pi-setup.sh    # 环境安装（首次约 20 分钟，webkit 依赖大）
PI_HOST=<PI_IP> bash deploy/pi4/03-pi-deploy.sh    # 部署程序（release-pi4/ 已有产物时）
PI_HOST=<PI_IP> bash deploy/pi4/04-pi-verify.sh    # 实机验证（应 9 PASS / 0 FAIL）

# 产物不存在时先编译（WSL x86 速度，约 2~5 分钟）：
bash deploy/pi4/01-cross-build.sh
```

连接参数可用环境变量覆盖：`PI_HOST= PI_USER= PI_PASS=`（如 `PI_HOST=<PI_IP> bash deploy/pi4/02-pi-setup.sh`）。

## 各步骤详解

### 1. 交叉编译（01-cross-build.sh）

WSL Ubuntu 一次性准备（装过可跳过）：

```bash
sudo dpkg --add-architecture arm64 && sudo apt update
sudo apt install -y gcc-aarch64-linux-gnu pkg-config \
     libwebkit2gtk-4.1-dev:arm64 libgtk-3-dev:arm64 libglib2.0-dev:arm64 \
     libsoup-3.0-dev:arm64 libudev-dev:arm64 librsvg2-dev:arm64 \
     -o Dpkg::Options::="--force-overwrite"    # X11 头文件跨架构内容相同，覆盖安全
curl https://sh.rustup.rs | sh                  # Rust 工具链
```

脚本核心（原理，供移植到其它 CI）：

```bash
export PKG_CONFIG_LIBDIR=/usr/lib/aarch64-linux-gnu/pkgconfig:/usr/share/pkgconfig
export PKG_CONFIG_PATH=$PKG_CONFIG_LIBDIR PKG_CONFIG_SYSROOT_DIR=/ PKG_CONFIG_ALLOW_CROSS=1
export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=aarch64-linux-gnu-gcc
cargo build --release --target aarch64-unknown-linux-gnu
```

> 源码需先 rsync 到 WSL 原生目录（如 `~/build/ch347-toolbox`）——drvfs（/mnt/*）上编译极慢。
> 前端 dist 复用任意平台的 `npm run build` 产物（custom-protocol 内嵌）。

### 2. Pi 环境（02-pi-setup.sh）

| 事项 | 说明 |
|---|---|
| 内核驱动 | 官方 `Driver/CH341PAR_LINUX/.../driver/ch34x_pis.c`，在 6.18 内核上**零补丁**可编；`make && sudo insmod`，插入 CH347 后 `dmesg` 可见 `USB device ch34x_pis #200 now attached` |
| 设备节点 | `/dev/ch34x_pis0`（本内核 devtmpfs 无 `/dev/usb` 前缀；程序两种路径都扫） |
| udev 权限 | 节点默认 `root:root 0600`，规则 `KERNEL=="ch34x_pis*", MODE="0666"` → `/etc/udev/rules.d/99-ch34x_pis.rules` |
| GUI 运行库 | `sudo apt install libwebkit2gtk-4.1-0 libjavascriptcoregtk-4.1-0`（依赖闭包 115+ 包，Pi 上约 20 分钟） |

重刷系统后重跑本脚本即可：先 `ssh-keygen -R` 清旧主机密钥（重刷必换），其余步骤全部幂等。

### 3. 部署布局（03-pi-deploy.sh）

```
~/toolbox/
├── ch347-toolbox      主程序（ELF aarch64，内嵌前端）
├── libch347.so        沁恒官方 aarch64 用户态库
├── smoke.sh           验证脚本
└── assets/lcd/        LCD 状态页（connect / busy_flash / busy_debug / busy_test）
~/ch34x/               内核驱动源码 + ch34x_pis.ko
```

### 4. 验证（04-pi-verify.sh）

9 项断言：MCP 工具列表 ≥41、枚举 CH347F、open、board_status、exio_online(0x6F)、
i2c_scan 见 0x6F、lcd_fill 蓝屏、lcd_show 接线引导图、close。
验证后 LCD 停在**接线引导图**（安全态）。

## 日常运行

```bash
# 桌面 GUI（Pi 接显示器）
cd ~/toolbox && DISPLAY=:0 ./ch347-toolbox

# 无头 MCP（SSH 会话；Tauri 建窗口仍需 X 授权）
cd ~/toolbox && DISPLAY=:0 XAUTHORITY=$HOME/.Xauthority \
  CH347_MCP_AUTOSTART=1 CH347_MCP_PORT=<端口> CH347_MCP_TOKEN=<令牌> ./ch347-toolbox
```

## 可选配置

```bash
# 开机自动加载内核驱动
sudo cp ~/ch34x/ch34x_pis.ko /lib/modules/$(uname -r)/ && sudo depmod -a
echo ch34x_pis | sudo tee /etc/modules-load.d/ch34x_pis.conf

# CH347 的 UART 口注册为 ttyUSB（串口面板需要）
sudo modprobe usbserial vendor=0x1a86 product=0x55de

# SWD 烧录：自编译支持 CH347 的 OpenOCD 后
export CH347_OPENOCD_DIR=/path/to/openocd    # 内含 bin/openocd + scripts/
```

## 常见问题

| 现象 | 处理 |
|---|---|
| SSH 报 REMOTE HOST IDENTIFICATION HAS CHANGED | 系统重刷过，`ssh-keygen -R <PI_IP>` 后重连（02 脚本已内置） |
| `/dev/ch34x_pis0` 不存在 | `lsmod | grep ch34x` 看模块；`lsusb` 看 1a86 设备；插拔一次 CH347 |
| 打开设备失败 | `ls -la /dev/ch34x_pis0` 权限是否 0666（重跑 02 的 udev 段） |
| 应用起不来、ldd 有 not found | 缺 webkit 库（02 的第 4 步） |
| SSH 里 GUI/MCP 起不来 | 带 `DISPLAY=:0 XAUTHORITY=$HOME/.Xauthority`；无桌面时 `sudo apt install xvfb` 后 `xvfb-run ./ch347-toolbox` |
| MCP 端口/令牌 | 属用户环境，勿写入文档/代码；无头模式用环境变量传入 |

## 产物归档

Windows 侧 `ch347-toolbox/release-pi4/`（gitignore，仅本机归档）；可复现构建见上文第 1 节。
x86_64 Linux 版（WSL/桌面 Linux）见 `release-linux/` 与 [README 的 Linux 构建章节](../../README.md)。

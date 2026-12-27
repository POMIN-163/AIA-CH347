#!/usr/bin/env bash
# =====================================================================
# 02-pi-setup.sh —— 树莓派首次环境安装（内核驱动 + udev + GUI 运行库）
# 在 WSL 运行；可带环境变量 PI_HOST= PI_USER= PI_PASS= 覆盖默认值
# 重刷过系统后直接重跑本脚本即可（会先清掉旧主机密钥记录）
# =====================================================================
set -euo pipefail
PI_HOST=${PI_HOST:?请用 PI_HOST=<IP> 指定树莓派地址}
PI_USER=${PI_USER:-pi}
PI_PASS=${PI_PASS:-pi}
PI="$PI_USER@$PI_HOST"
# 仓库根 = 本脚本上两级目录
REPO="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
KMOD_SRC=$REPO/Driver/CH341PAR_LINUX/CH341PAR_LINUX/driver

SSHOPTS="-o StrictHostKeyChecking=no -o ConnectTimeout=10"
run()  { sshpass -p "$PI_PASS" ssh $SSHOPTS "$PI" "$1"; }
put()  { sshpass -p "$PI_PASS" scp $SSHOPTS "$@"; }

# 重刷系统后主机密钥必变：先移除旧记录（仅限自管实验板）
ssh-keygen -R "$PI_HOST" >/dev/null 2>&1 || true

echo "== 1/5 内核头文件与编译工具 =="
run 'ls /lib/modules/$(uname -r)/build >/dev/null 2>&1 && echo 头文件已装 || \
    echo pi | sudo -S apt-get install -y -qq raspberrypi-kernel-headers build-essential 2>&1 | tail -1; \
    which make >/dev/null || echo pi | sudo -S apt-get install -y -qq build-essential 2>&1 | tail -1; \
    ls /lib/modules/$(uname -r)/build >/dev/null 2>&1 && echo HEADERS_OK || { echo HEADERS_MISSING; exit 1; }'

echo "== 2/5 编译并加载 ch34x_pis 内核驱动 =="
run 'mkdir -p ~/ch34x'
put "$KMOD_SRC/ch34x_pis.c" "$KMOD_SRC/Makefile" "$PI:~/ch34x/"
run 'cd ~/ch34x && make clean >/dev/null 2>&1; make 2>&1 | tail -3 && ls *.ko'
run 'echo '"$PI_PASS"' | sudo -S sh -c "rmmod ch34x_pis 2>/dev/null; insmod ~/ch34x/ch34x_pis.ko" 2>&1 | grep -v "^rmmod" || true'
run 'lsmod | grep ch34x >/dev/null && echo 模块已加载 || { echo 模块加载失败; dmesg | tail -5; exit 1; }'

echo "== 3/5 udev 规则（免 sudo 访问设备节点）=="
run 'echo '"$PI_PASS"' | sudo -S sh -c "echo KERNEL==\\\"ch34x_pis*\\\", MODE=\\\"0666\\\" > /etc/udev/rules.d/99-ch34x_pis.rules; udevadm control --reload"'
run 'echo '"$PI_PASS"' | sudo -S sh -c "rmmod ch34x_pis 2>/dev/null; insmod ~/ch34x/ch34x_pis.ko"'
sleep 2

echo "== 4/5 GUI 运行库（webkit2gtk，桌面默认不带）=="
run 'dpkg -s libwebkit2gtk-4.1-0 >/dev/null 2>&1 && echo 已安装 || \
    echo pi | sudo -S apt-get install -y -qq libwebkit2gtk-4.1-0 libjavascriptcoregtk-4.1-0 2>&1 | tail -1'

echo "== 5/5 检查 CH347 探测与设备节点 =="
run 'lsusb | grep -i 1a86 || echo 警告:未在 USB 上发现 CH347'
run 'ls -la /dev/ch34x_pis* 2>/dev/null || ls -la /dev/usb/ch34x_pis* 2>/dev/null || echo 节点未出现（插拔一次 CH347 再试）"'
echo "PI_SETUP_DONE"

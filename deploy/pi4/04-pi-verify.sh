#!/usr/bin/env bash
# =====================================================================
# 04-pi-verify.sh —— 树莓派实机闭环验证（真实 CH347 硬件走 MCP 全链路）
# 在树莓派上运行 ~/toolbox/smoke.sh 并回收结果
# =====================================================================
set -euo pipefail
PI_HOST=${PI_HOST:?请用 PI_HOST=<IP> 指定树莓派地址}
PI_USER=${PI_USER:-pi}
PI_PASS=${PI_PASS:-pi}
PI="$PI_USER@$PI_HOST"
SSHOPTS="-o StrictHostKeyChecking=no -o ConnectTimeout=10"

sshpass -p "$PI_PASS" ssh $SSHOPTS "$PI" \
  'cd ~/toolbox && DISPLAY=:0 XAUTHORITY=$HOME/.Xauthority bash smoke.sh 2>&1'

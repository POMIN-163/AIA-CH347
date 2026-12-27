#!/usr/bin/env bash
# =====================================================================
# 03-pi-deploy.sh —— 部署程序与资源到树莓派 ~/toolbox/
# 前置：01-cross-build.sh 已产出 ch347-toolbox/release-pi4/
# =====================================================================
set -euo pipefail
PI_HOST=${PI_HOST:?请用 PI_HOST=<IP> 指定树莓派地址}
PI_USER=${PI_USER:-pi}
PI_PASS=${PI_PASS:-pi}
PI="$PI_USER@$PI_HOST"
# 仓库根 = 本脚本上两级目录
REPO="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
OUT=$REPO/ch347-toolbox/release-pi4

SSHOPTS="-o StrictHostKeyChecking=no -o ConnectTimeout=10"
run() { sshpass -p "$PI_PASS" ssh $SSHOPTS "$PI" "$1"; }
put() { sshpass -p "$PI_PASS" scp $SSHOPTS "$@"; }

[ -f "$OUT/ch347-toolbox" ] || { echo "产物缺失，先跑 01-cross-build.sh"; exit 1; }

run 'mkdir -p ~/toolbox/assets/lcd'
put "$OUT/ch347-toolbox" "$OUT/libch347.so" "$PI:~/toolbox/"
put "$OUT/assets/lcd/"*.png "$REPO/deploy/pi4/smoke.sh" "$PI:~/toolbox/"
run 'chmod +x ~/toolbox/ch347-toolbox ~/toolbox/smoke.sh'
run 'cd ~/toolbox && echo "缺失库: $(ldd ch347-toolbox | grep -c \"not found\")"'
echo "PI_DEPLOY_DONE"

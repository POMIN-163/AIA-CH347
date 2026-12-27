#!/usr/bin/env bash
# =====================================================================
# smoke.sh —— 在树莓派本机运行的实机验证（由 04-pi-verify.sh 触发）
# 覆盖：MCP 服务 → 设备枚举/开关 → 板级电源/GPIO → EXIO 扩展桥 →
#       I2C 总线扫描 → LCD 整帧显示
# =====================================================================
set -u
cd "$(dirname "$0")"
export CH347_MCP_AUTOSTART=1 CH347_MCP_PORT=4473
export CH347_MCP_TOKEN=${CH347_MCP_TOKEN:-$(head -c 24 /dev/urandom | xxd -p)}
export DISPLAY=${DISPLAY:-:0}
export XAUTHORITY=${XAUTHORITY:-$HOME/.Xauthority}
export LD_LIBRARY_PATH="$(pwd)${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
PORT=$CH347_MCP_PORT

./ch347-toolbox >/tmp/tbx_pi.log 2>&1 &
APP=$!
cleanup() { kill "$APP" 2>/dev/null; wait "$APP" 2>/dev/null; }
trap cleanup EXIT
sleep 8

T="Authorization: Bearer $CH347_MCP_TOKEN"
H1="Content-Type: application/json"
H2="Accept: application/json, text/event-stream"
HDR=$(mktemp)

R=$(curl -si -m 20 -D "$HDR" "http://127.0.0.1:$PORT/mcp" -X POST -H "$T" -H "$H1" -H "$H2" \
  -d '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"pismoke","version":"0"}}}')
SID=$(grep -i '^mcp-session-id:' "$HDR" | tr -d '\r' | awk '{print $2}')
rm -f "$HDR"
if [ -z "$SID" ]; then
  echo "INIT FAILED（应用日志尾部）："; tail -10 /tmp/tbx_pi.log; exit 1
fi
post() { curl -s -m 60 "http://127.0.0.1:$PORT/mcp" -X POST -H "$T" -H "Mcp-Session-Id: $SID" -H "$H1" -H "$H2" -d "$1"; }
post '{"jsonrpc":"2.0","method":"notifications/initialized"}' >/dev/null
call() { post "{\"jsonrpc\":\"2.0\",\"id\":$1,\"method\":\"tools/call\",\"params\":{\"name\":\"$2\",\"arguments\":$3}}" | sed -n 's/^data: //p' | tail -1; }

PASS=0; FAIL=0
chk() { # chk 名称 条件(0=通过)
  if [ "$2" = 0 ]; then PASS=$((PASS+1)); echo "PASS $1"; else FAIL=$((FAIL+1)); echo "FAIL $1"; fi
}

R=$(post '{"jsonrpc":"2.0","id":10,"method":"tools/list"}'); N=$(echo "$R" | grep -o '"name":' | wc -l)
chk "MCP 工具列表($N 项)" $([ "$N" -ge 41 ] && echo 0 || echo 1)

R=$(call 11 ch347_list_devices '{}')
echo "$R" | grep -q CH347F; chk "枚举到 CH347F" $?

R=$(call 12 ch347_open '{"index":0}')
echo "$R" | grep -q '"index":0'; chk "打开设备" $?

R=$(call 13 board_status '{"index":0}')
echo "$R" | grep -q pwr_3v3; chk "板级状态读回" $?

R=$(call 14 exio_online '{"index":0}')
echo "$R" | grep -q '"online":true'; chk "EXIO 扩展桥在线" $?

R=$(call 15 i2c_scan '{"index":0}')
echo "$R" | grep -q 0x6F; chk "I2C 扫描见 0x6F" $?

R=$(call 16 lcd_fill '{"index":0,"color":"#0000FF"}')
echo "$R" | grep -q duration_ms; chk "LCD 整帧写屏" $?

R=$(call 17 lcd_show '{"index":0,"name":"connect"}')
echo "$R" | grep -q duration_ms; chk "LCD 接线引导页" $?

R=$(call 18 ch347_close '{"index":0}')
echo "$R" | grep -q '"closed":true'; chk "关闭设备" $?

echo "== $PASS PASS / $FAIL FAIL =="
[ "$FAIL" = 0 ]

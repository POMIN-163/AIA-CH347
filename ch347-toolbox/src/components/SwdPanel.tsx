import { useEffect, useRef, useState } from "react";
import { useSyncExternalStore } from "react";
import { open as openFileDialog } from "@tauri-apps/plugin-dialog";
import { api, isMock } from "../api";
import type { SwdResult } from "../api";
import { getState, subscribe } from "../deviceStore";

const SPEEDS = [1000, 2000, 5000, 10000];

function basename(p: string) {
  return p.split(/[\\/]/).pop() ?? p;
}

export default function SwdPanel() {
  const s = useSyncExternalStore(subscribe, getState);
  const idx = s.connectedIndex;
  const idxRef = useRef<number | null>(null);
  idxRef.current = idx;
  const [targets, setTargets] = useState<string[]>([]);
  const [filter, setFilter] = useState("");
  const [target, setTarget] = useState("");
  const [transport, setTransport] = useState("swd");
  const [speed, setSpeed] = useState(1000);
  const [verify, setVerify] = useState(true);
  const [reset, setReset] = useState(true);
  const [firmware, setFirmware] = useState("");
  const [busy, setBusy] = useState<"detect" | "flash" | null>(null);
  const [result, setResult] = useState<(SwdResult & { action: string }) | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const logRef = useRef<HTMLPreElement>(null);

  const [onFw, setOnFw] = useState("");
  const [onBusy, setOnBusy] = useState(false);
  const [onResult, setOnResult] = useState<SwdResult | null>(null);
  const onLogRef = useRef<HTMLPreElement>(null);

  useEffect(() => {
    api.swdTargets().then((list) => {
      setTargets(list);
      const f1 = list.find((t) => t.endsWith("stm32f1x.cfg"));
      if (f1) setTarget(f1);
    }).catch((e) => setErr(String(e)));
  }, []);

  useEffect(() => {
    if (logRef.current) logRef.current.scrollTop = logRef.current.scrollHeight;
    if (onLogRef.current) onLogRef.current.scrollTop = onLogRef.current.scrollHeight;
  }, [result, onResult]);

  const visible = filter
    ? targets.filter((t) => t.toLowerCase().includes(filter.toLowerCase()))
    : targets;

  async function browse() {
    if (isMock) {
      setFirmware("demo_app.elf");
      return;
    }
    try {
      const picked = await openFileDialog({
        title: "选择固件文件",
        filters: [
          { name: "固件", extensions: ["elf", "hex", "bin", "axf", "out"] },
          { name: "所有文件", extensions: ["*"] },
        ],
      });
      if (typeof picked === "string") setFirmware(picked);
    } catch (e) {
      setErr(String(e));
    }
  }

  async function detect() {
    if (!target) return;
    setBusy("detect");
    setErr(null);
    try {
      const res = await api.swdDetect(target, speed, transport);
      setResult({ ...res, action: "检测连接" });
    } catch (e) {
      setErr(String(e));
    } finally {
      setBusy(null);
    }
  }

  async function flash() {
    if (!target || !firmware.trim()) { setErr("请选择目标芯片并填写固件路径"); return; }
    setBusy("flash");
    setErr(null);
    try {
      const res = await api.swdFlash({ target, firmware: firmware.trim(), verify, reset, speedKhz: speed, transport });
      setResult({ ...res, action: "烧录" });
    } catch (e) {
      setErr(String(e));
    } finally {
      setBusy(null);
    }
  }

  async function flashOnboard() {
    const i = idxRef.current;
    if (i === null || !onFw.trim()) return;
    setOnBusy(true);
    setErr(null);
    try {
      setOnResult(await api.stm32FlashOnboard(i, onFw.trim(), true));
    } catch (e) { setErr(String(e)); } finally { setOnBusy(false); }
  }

  return (
    <>
      <section className="panel">
        <h3>板载 STM32F030 一键烧录 {idx === null && <span className="badge warn">请先在右上角连接设备</span>}</h3>
        <div className="row hint">
          自动完成：拉高 BOOT → 复位进入 Bootloader → 释放 CH347 → OpenOCD SWD 烧录 → 拉低 BOOT → 复位运行 → 回连设备。
        </div>
        <div className="row">
          <label className="grow">固件
            <input value={onFw} placeholder="ELF/HEX/BIN 路径" onChange={(e) => setOnFw(e.target.value)} />
          </label>
          <button onClick={() => {
            if (isMock) { setOnFw("onboard.elf"); return; }
            void openFileDialog({
              title: "选择板载固件",
              filters: [
                { name: "固件", extensions: ["elf", "hex", "bin", "axf", "out"] },
                { name: "所有文件", extensions: ["*"] },
              ],
            }).then((picked) => {
              if (typeof picked === "string") setOnFw(picked);
            }).catch((e) => setErr(String(e)));
          }}>浏览…</button>
          <button className="primary" disabled={idx === null || onBusy || !onFw.trim()} onClick={() => void flashOnboard()}>
            {onBusy ? "烧录中…" : "一键烧录"}
          </button>
        </div>
        {onResult && (
          <>
            <div className={`row ${onResult.success ? "ok" : "error"}`}>
              一键烧录{onResult.success ? "成功" : "失败"} · 耗时 {onResult.duration_ms}ms{onFw && ` · ${basename(onFw.trim())}`}
            </div>
            <pre ref={onLogRef} className="swd-log">{onResult.log || "（无输出）"}</pre>
          </>
        )}
      </section>
      <section className="panel">
        <h3>通用 SWD/JTAG 烧录（内置 OpenOCD，任意目标芯片）</h3>
      <div className="row hint">
        需 CH347 处于 JTAG/SWD 模式；请先在右上角断开 I2C/SPI 连接，避免 USB 接口占用冲突。
      </div>
      <div className="row">
        <label>筛选 <input value={filter} placeholder="如 stm32" onChange={(e) => setFilter(e.target.value)} /></label>
        <label>目标芯片
          <select value={target} onChange={(e) => setTarget(e.target.value)}>
            {!visible.length && <option value="">（无匹配）</option>}
            {visible.map((t) => <option key={t} value={t}>{t}</option>)}
          </select>
        </label>
        <label>传输
          <select value={transport} onChange={(e) => setTransport(e.target.value)}>
            <option value="swd">SWD</option>
            <option value="jtag">JTAG</option>
          </select>
        </label>
        <label>速度
          <select value={speed} onChange={(e) => setSpeed(Number(e.target.value))}>
            {SPEEDS.map((s) => <option key={s} value={s}>{s} kHz</option>)}
          </select>
        </label>
      </div>
      <div className="row">
        <label className="grow">固件
          <input value={firmware} placeholder="ELF/HEX/BIN 路径" onChange={(e) => setFirmware(e.target.value)} />
        </label>
        <button onClick={() => void browse()}>浏览…</button>
        <label><input type="checkbox" checked={verify} onChange={(e) => setVerify(e.target.checked)} /> 校验</label>
        <label><input type="checkbox" checked={reset} onChange={(e) => setReset(e.target.checked)} /> 复位</label>
      </div>
      <div className="row">
        <button disabled={!target || busy !== null} onClick={() => void detect()}>
          {busy === "detect" ? "检测中…" : "检测连接"}
        </button>
        <button className="primary" disabled={!target || !firmware.trim() || busy !== null} onClick={() => void flash()}>
          {busy === "flash" ? "烧录中…" : "开始烧录"}
        </button>
      </div>
      {result && (
        <>
          <div className={`row ${result.success ? "ok" : "error"}`}>
            {result.action}{result.success ? "成功" : "失败"} · 耗时 {result.duration_ms}ms
            {firmware && result.action === "烧录" && ` · ${basename(firmware.trim())}`}
          </div>
          <pre ref={logRef} className="log swd-log">{result.log || "（无输出）"}</pre>
        </>
      )}
      {err && <div className="error">{err}</div>}
      </section>
    </>
  );
}

import { useEffect, useRef, useState } from "react";
import { api, ComPortInfo } from "../api";

const BAUDS = [9600, 19200, 38400, 57600, 115200, 230400, 460800, 921600, 2000000];

interface Line { t: number; dir: "rx" | "tx"; hex: string }

function hexToAscii(hex: string): string {
  const c = hex.replace(/\s+/g, "");
  let out = "";
  for (let i = 0; i + 1 < c.length; i += 2) {
    const v = parseInt(c.substr(i, 2), 16);
    out += v >= 0x20 && v < 0x7f ? String.fromCharCode(v) : ".";
  }
  return out;
}

function fmtHex(hex: string): string {
  return hex.replace(/\s+/g, "").replace(/(..)/g, "$1 ").trim();
}

/** 单个串口终端：直接打开 Windows COM 口（CH347 串口模式枚举为 COMx） */
function SerialChannel({ label, ports, refresh }: { label: string; ports: ComPortInfo[]; refresh: () => void }) {
  const [port, setPort] = useState<string>("");
  const [baud, setBaud] = useState(115200);
  const [parity, setParity] = useState(0);
  const [stopBits, setStopBits] = useState(0);
  const [opened, setOpened] = useState(false);
  const [input, setInput] = useState("");
  const [sendHex, setSendHex] = useState(false);
  const [view, setView] = useState<"hex" | "ascii">("hex");
  const [lines, setLines] = useState<Line[]>([]);
  const timer = useRef<number | undefined>(undefined);
  const portRef = useRef<string>("");
  portRef.current = port;

  useEffect(() => () => {
    if (portRef.current) void api.comClose(portRef.current).catch(() => {});
    if (timer.current) window.clearInterval(timer.current);
  }, []);

  async function open() {
    if (!port) return;
    await api.comOpen(port, baud, parity, stopBits);
    setOpened(true);
    timer.current = window.setInterval(async () => {
      const p = portRef.current;
      if (!p) return;
      try {
        const hexData = await api.comRead(p, 512);
        if (hexData) setLines((ls) => [...ls.slice(-500), { t: Date.now(), dir: "rx", hex: hexData }]);
      } catch { /* 拔出等，静默 */ }
    }, 100);
  }

  async function close() {
    if (timer.current) window.clearInterval(timer.current);
    if (portRef.current) await api.comClose(portRef.current).catch(() => {});
    setOpened(false);
  }

  async function send() {
    const p = port;
    if (!p || !input) return;
    const hexStr = sendHex
      ? input.replace(/\s+/g, "").toUpperCase()
      : Array.from(new TextEncoder().encode(input)).map((b) => b.toString(16).padStart(2, "0")).join("");
    if (hexStr.length % 2 !== 0) return;
    await api.comWrite(p, hexStr);
    setLines((ls) => [...ls.slice(-500), { t: Date.now(), dir: "tx", hex: hexStr }]);
    setInput("");
  }

  return (
    <section className="panel">
      <h3>
        {label}
        <span className={`dot ${opened ? "on" : "off"}`} />
        {opened ? `已打开 ${port}` : "未打开"}
      </h3>
      <div className="row">
        <select value={port} disabled={opened} onChange={(e) => setPort(e.target.value)}>
          <option value="">选择 COM 口…</option>
          {ports.map((c) => (
            <option key={c.name} value={c.name}>
              {c.name} {c.is_ch347 ? "CH347" : c.description ? c.description : ""}
            </option>
          ))}
        </select>
        <select value={baud} disabled={opened} onChange={(e) => setBaud(Number(e.target.value))}>
          {BAUDS.map((b) => <option key={b} value={b}>{b}</option>)}
        </select>
        <select value={parity} disabled={opened} onChange={(e) => setParity(Number(e.target.value))}>
          <option value={0}>None</option><option value={1}>Odd</option><option value={2}>Even</option>
        </select>
        <select value={stopBits} disabled={opened} onChange={(e) => setStopBits(Number(e.target.value))}>
          <option value={0}>1 stop</option><option value={2}>2 stop</option>
        </select>
        {!opened && <button onClick={refresh}>刷新端口</button>}
        {opened ? <button className="danger" onClick={() => void close()}>关闭</button>
                : <button className="primary" disabled={!port} onClick={() => void open()}>打开</button>}
      </div>
      <div className="log">
        {lines.map((l, k) => (
          <div key={k} className={l.dir}>
            <span className="ts">{new Date(l.t).toLocaleTimeString()}</span>
            <span className="tag">{l.dir.toUpperCase()}</span>
            {view === "hex"
              ? <span className="hex">{fmtHex(l.hex)}</span>
              : <span className="ascii">{hexToAscii(l.hex)}</span>}
          </div>
        ))}
        {!lines.length && <div className="empty">暂无数据</div>}
      </div>
      <div className="row">
        <input
          value={input}
          placeholder={sendHex ? "HEX 如 55 AA 01" : "ASCII 文本"}
          onChange={(e) => setInput(e.target.value)}
          onKeyDown={(e) => e.key === "Enter" && void send()}
          disabled={!opened}
        />
        <label><input type="checkbox" checked={sendHex} onChange={(e) => setSendHex(e.target.checked)} />HEX 发送</label>
        <label>显示
          <select className="view" value={view} onChange={(e) => setView(e.target.value === "ascii" ? "ascii" : "hex")}>
            <option value="hex">HEX</option>
            <option value="ascii">ASCII</option>
          </select>
        </label>
        <button className="primary" disabled={!opened} onClick={() => void send()}>发送</button>
        <button onClick={() => setLines([])}>清空</button>
      </div>
    </section>
  );
}

export default function UartPanel() {
  const [ports, setPorts] = useState<ComPortInfo[]>([]);
  const refresh = () => void api.comList().then(setPorts).catch(() => {});
  useEffect(() => {
    refresh();
    const t = window.setInterval(refresh, 3000);
    return () => window.clearInterval(t);
  }, []);
  return (
    <div className="uart-grid">
      <SerialChannel label="串口 1" ports={ports} refresh={refresh} />
      <SerialChannel label="串口 2" ports={ports} refresh={refresh} />
    </div>
  );
}

import { useState } from "react";
import { api } from "../api";
import { getState, subscribe } from "../deviceStore";
import { useSyncExternalStore } from "react";

const SPEEDS = [
  { mode: 1, label: "100kHz 标准" },
  { mode: 2, label: "400kHz 快速" },
  { mode: 3, label: "750kHz 高速" },
  { mode: 5, label: "200kHz" },
  { mode: 6, label: "1MHz" },
];

export default function I2cPanel() {
  const s = useSyncExternalStore(subscribe, getState);
  const [speed, setSpeed] = useState(1);
  const [found, setFound] = useState<string[]>([]);
  const [scanning, setScanning] = useState(false);
  const [devAddr, setDevAddr] = useState("50");
  const [reg, setReg] = useState("00");
  const [readLen, setReadLen] = useState(8);
  const [writeHex, setWriteHex] = useState("");
  const [result, setResult] = useState<string>("");
  const [err, setErr] = useState<string | null>(null);

  const idx = s.connectedIndex;
  const need = idx === null;

  function parseAddr(v: string): number {
    return parseInt(v.replace(/^0x/i, ""), 16) || 0;
  }

  async function scan() {
    if (idx === null) return;
    setScanning(true);
    setFound([]);
    setErr(null);
    await api.i2cSetSpeed(idx, speed);
    const hits: string[] = [];
    for (let addr = 0x08; addr <= 0x77; addr++) {
      try {
        // 探测帧：地址字节 + 读 1 字节，无应答(NACK)会抛错
        await api.i2cTransfer(idx, addr, "", 1);
        hits.push(`0x${addr.toString(16).padStart(2, "0").toUpperCase()}`);
        setFound([...hits]);
      } catch { /* 无应答 */ }
    }
    setScanning(false);
  }

  async function readRegs() {
    if (idx === null) return;
    setErr(null);
    try {
      const out = await api.i2cTransfer(idx, parseAddr(devAddr), reg.replace(/^0x/i, "").padStart(2, "0").toUpperCase(), readLen);
      setResult(out);
    } catch (e) {
      setErr(String(e));
    }
  }

  async function writeRegs() {
    if (idx === null || !writeHex) return;
    setErr(null);
    try {
      await api.i2cTransfer(idx, parseAddr(devAddr), writeHex.replace(/\s+/g, "").toUpperCase(), 0);
      setResult("写入成功");
    } catch (e) {
      setErr(String(e));
    }
  }

  return (
    <section className="panel">
      <h3>I²C 总线 {need && <span className="badge warn">请先在右上角连接设备</span>}</h3>
      <div className="row">
        <select value={speed} onChange={(e) => setSpeed(Number(e.target.value))}>
          {SPEEDS.map((sp) => <option key={sp.mode} value={sp.mode}>{sp.label}</option>)}
        </select>
        <button className="primary" disabled={need || scanning} onClick={() => void scan()}>
          {scanning ? "扫描中…" : "扫描总线 (0x08-0x77)"}
        </button>
        {found.length > 0 && <span className="ok">发现 {found.length} 个设备: {found.join(" ")}</span>}
      </div>
      <div className="row">
        <label>器件地址 <input className="short" value={devAddr} onChange={(e) => setDevAddr(e.target.value)} /></label>
        <label>寄存器 <input className="short" value={reg} onChange={(e) => setReg(e.target.value)} /></label>
        <label>长度 <input className="short num" type="number" min={1} max={512} value={readLen} onChange={(e) => setReadLen(Number(e.target.value))} /></label>
        <button disabled={need} onClick={() => void readRegs()}>读取</button>
      </div>
      <div className="row">
        <label>写数据(含寄存器) <input value={writeHex} placeholder="00 11 22" onChange={(e) => setWriteHex(e.target.value)} /></label>
        <button disabled={need || !writeHex} onClick={() => void writeRegs()}>写入</button>
      </div>
      {result && <div className="log"><div className="rx"><span className="tag">DATA</span><span className="hex">{result}</span></div></div>}
      {err && <div className="error">{err}</div>}
    </section>
  );
}

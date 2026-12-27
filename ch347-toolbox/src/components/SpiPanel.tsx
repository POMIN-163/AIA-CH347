import { useState } from "react";
import { useSyncExternalStore } from "react";
import { api } from "../api";
import { getState, subscribe } from "../deviceStore";

const FREQS = [60000000, 48000000, 36000000, 30000000, 24000000, 18000000, 12000000, 9000000, 6000000, 3000000, 1500000, 750000, 375000];

export default function SpiPanel() {
  const s = useSyncExternalStore(subscribe, getState);
  const [mode, setMode] = useState(0);
  const [freq, setFreq] = useState(6000000);
  const [cs, setCs] = useState(0);
  const [txHex, setTxHex] = useState("");
  const [rxLen, setRxLen] = useState(8);
  const [log, setLog] = useState<{ dir: string; hex: string }[]>([]);
  const [err, setErr] = useState<string | null>(null);

  const idx = s.connectedIndex;
  const need = idx === null;

  async function init() {
    if (idx === null) return;
    setErr(null);
    try {
      await api.spiInit(idx, { mode, clock: 0, byteOrder: 1, freqHz: freq });
      setLog((l) => [...l, { dir: "CFG", hex: `Mode${mode} ${(freq / 1e6).toFixed(2)}MHz CS${cs + 1}` }]);
    } catch (e) {
      setErr(String(e));
    }
  }

  async function transfer() {
    if (idx === null) return;
    setErr(null);
    const tx = txHex.replace(/\s+/g, "").toUpperCase();
    if (tx && tx.length % 2 !== 0) { setErr("HEX 长度须为偶数"); return; }
    try {
      const out = await api.spiTransfer(idx, cs, tx || "00".repeat(rxLen), tx ? rxLen : rxLen);
      if (tx) setLog((l) => [...l, { dir: "TX", hex: tx }]);
      setLog((l) => [...l, { dir: "RX", hex: out }]);
    } catch (e) {
      setErr(String(e));
    }
  }

  return (
    <section className="panel">
      <h3>SPI 总线 {need && <span className="badge warn">请先在右上角连接设备</span>}</h3>
      <div className="row">
        <label>模式
          <select value={mode} onChange={(e) => setMode(Number(e.target.value))}>
            {[0, 1, 2, 3].map((m) => <option key={m} value={m}>Mode {m}</option>)}
          </select>
        </label>
        <label>频率
          <select value={freq} onChange={(e) => setFreq(Number(e.target.value))}>
            {FREQS.map((f) => <option key={f} value={f}>{f >= 1e6 ? `${f / 1e6}MHz` : `${f / 1e3}kHz`}</option>)}
          </select>
        </label>
        <label>片选
          <select value={cs} onChange={(e) => setCs(Number(e.target.value))}>
            <option value={0}>CS1</option><option value={1}>CS2</option>
          </select>
        </label>
        <button className="primary" disabled={need} onClick={() => void init()}>应用配置</button>
      </div>
      <div className="row">
        <label>发送 <input value={txHex} placeholder="HEX 如 9F 00（空=纯读）" onChange={(e) => setTxHex(e.target.value)} /></label>
        <label>读长 <input className="short num" type="number" min={1} max={4096} value={rxLen} onChange={(e) => setRxLen(Number(e.target.value))} /></label>
        <button className="primary" disabled={need} onClick={() => void transfer()}>传输</button>
        <button onClick={() => setLog([])}>清空</button>
      </div>
      <div className="log">
        {log.map((l, k) => <div key={k} className={l.dir === "RX" ? "rx" : l.dir === "TX" ? "tx" : ""}><span className="tag">{l.dir}</span><span className="hex">{l.hex}</span></div>)}
        {!log.length && <div className="empty">暂无数据</div>}
      </div>
      {err && <div className="error">{err}</div>}
    </section>
  );
}

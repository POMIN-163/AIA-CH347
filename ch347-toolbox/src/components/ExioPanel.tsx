import { useEffect, useRef, useState } from "react";
import { useSyncExternalStore } from "react";
import { api } from "../api";
import type { ExioInfo } from "../api";
import { getState, subscribe } from "../deviceStore";

const MODE_NAMES = ["未配置", "IO", "PWM", "ADC"];

/** STM32 扩展桥：CH1-4 多功能（IO/PWM/ADC），CH5-8 普通 IO，经 I2C（默认 0x6F） */
export default function ExioPanel() {
  const s = useSyncExternalStore(subscribe, getState);
  const idx = s.connectedIndex;
  const idxRef = useRef<number | null>(null);
  idxRef.current = idx;

  const [addr, setAddr] = useState(0x6f);
  const addrRef = useRef(addr);
  addrRef.current = addr;
  const [addrText, setAddrText] = useState("6F");
  const [newAddrText, setNewAddrText] = useState("70");
  // 初始地址取上次 set_addr 保存的值（%APPDATA% exio.json），换地址后无需每次手改
  useEffect(() => {
    void api.exioSavedAddr().then((a) => {
      if (a !== null && a !== undefined) {
        setAddr(a);
        setAddrText(a.toString(16).toUpperCase());
      }
    }).catch(() => {});
  }, []);  const [info, setInfo] = useState<ExioInfo | null>(null);
  const [modes, setModes] = useState<number[]>(Array(8).fill(0));
  const modesRef = useRef(modes);
  modesRef.current = modes;
  const [dirs, setDirs] = useState<number[]>(Array(8).fill(0)); // 0=输入 1=输出
  const [levels, setLevels] = useState<(boolean | null)[]>(Array(8).fill(null));
  const [freqs, setFreqs] = useState<number[]>([1000, 2000, 5000, 10000]);
  const [dutys, setDutys] = useState<number[]>([10, 25, 50, 75]);
  const [pwmOn, setPwmOn] = useState<boolean[]>(Array(4).fill(false));
  const [adcs, setAdcs] = useState<({ millivolt: number; raw: number } | null)[]>(Array(4).fill(null));
  const [autoAdc, setAutoAdc] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const need = idx === null;

  useEffect(() => { setInfo(null); }, [idx]);

  useEffect(() => {
    if (!autoAdc) return;
    let alive = true;
    const t = window.setInterval(async () => {
      const i = idxRef.current;
      if (i === null || !alive) return;
      for (let ch = 0; ch < 4; ch++) {
        if (modesRef.current[ch] !== 3) continue;
        try {
          const v = await api.exioAdcGet(i, ch, addrRef.current);
          setAdcs((p) => { const n = [...p]; n[ch] = v; return n; });
        } catch { /* 轮询失败忽略，等待下次 */ }
      }
    }, 800);
    return () => { alive = false; window.clearInterval(t); };
  }, [autoAdc]);

  function parseAddr(text: string, fallback: number): number {
    const v = parseInt(text.trim().replace(/^0x/i, ""), 16);
    return Number.isFinite(v) && v > 0 && v < 0x78 ? v : fallback;
  }

  async function probe() {
    const i = idxRef.current;
    if (i === null) return;
    try { setInfo(await api.exioOnline(i, addr)); setErr(null); } catch (e) { setErr(String(e)); }
  }

  async function run(fn: () => Promise<void>) {
    try { await fn(); setErr(null); } catch (e) { setErr(String(e)); }
  }

  function setMode(ch: number, mode: number) {
    void run(async () => {
      const i = idxRef.current;
      if (i === null) return;
      await api.exioSetMode(i, ch, mode, addr);
      setModes((p) => { const n = [...p]; n[ch] = mode; return n; });
      if (mode !== 3) setAdcs((p) => { const n = [...p]; n[ch] = null; return n; });
    });
  }

  function ioCfg(ch: number, inout: number) {
    void run(async () => {
      const i = idxRef.current;
      if (i === null) return;
      // 未设过 IO 模式的通道先补 set_mode（CH5-8 面板无模式选择，固件要求先有基础 IO 配置）
      if (modesRef.current[ch] !== 1) {
        await api.exioSetMode(i, ch, 1, addr);
        setModes((p) => { const n = [...p]; n[ch] = 1; return n; });
      }
      await api.exioIoConfig(i, ch, inout, 0, addr);
      setDirs((p) => { const n = [...p]; n[ch] = inout; return n; });
    });
  }

  function ioWrite(ch: number, out: boolean) {
    void run(async () => {
      const i = idxRef.current;
      if (i === null) return;
      await api.exioIoWrite(i, ch, out, addr);
      setLevels((p) => { const n = [...p]; n[ch] = out; return n; });
    });
  }

  function ioRead(ch: number) {
    void run(async () => {
      const i = idxRef.current;
      if (i === null) return;
      const r = await api.exioIoRead(i, ch, addr);
      setLevels((p) => { const n = [...p]; n[ch] = r.level; return n; });
    });
  }

  function pwm(ch: number, enable: boolean) {
    void run(async () => {
      const i = idxRef.current;
      if (i === null) return;
      await api.exioPwmSet(i, ch, freqs[ch], dutys[ch], enable, addr);
      setPwmOn((p) => { const n = [...p]; n[ch] = enable; return n; });
    });
  }

  function device(action: "cfgmode" | "exit_cfgmode" | "reset" | "set_addr") {
    void run(async () => {
      const i = idxRef.current;
      if (i === null) return;
      const newAddr = action === "set_addr" ? parseAddr(newAddrText, 0x70) : undefined;
      const r = await api.exioDevice(i, action, newAddr, addr);
      setInfo(r);
      if (action === "set_addr" && r.online) {
        setAddr(r.addr);
        setAddrText(r.addr.toString(16).toUpperCase());
      }
    });
  }

  const Lv = ({ ch }: { ch: number }) => (
    <span className={`pin-dot inline ${levels[ch] ? "hi" : "lo"}`} title={levels[ch] === null ? "未读取" : levels[ch] ? "高" : "低"} />
  );

  return (
    <section className="panel">
      <h3>
        STM32 扩展 IO（I2C 桥）
        {need && <span className="badge warn">请先在右上角连接设备</span>}
        {info && (info.online
          ? <span className="badge ok-badge">在线 @ 0x{info.addr.toString(16).toUpperCase()}{info.cfg_mode ? " · 配置模式" : ""}</span>
          : <span className="badge warn">离线</span>)}
      </h3>
      <div className="row">
        <label>地址 0x
          <input className="short" value={addrText} onChange={(e) => {
            setAddrText(e.target.value);
            setAddr(parseAddr(e.target.value, addr));
          }} />
        </label>
        <button disabled={need} onClick={() => void probe()}>检测在线</button>
        <button disabled={need} onClick={() => device("cfgmode")}>进入配置模式</button>
        <button disabled={need} onClick={() => device("exit_cfgmode")}>退出配置模式</button>
        <button disabled={need} onClick={() => device("reset")}>复位扩展板</button>
        <label>新地址 0x<input className="short" value={newAddrText} onChange={(e) => setNewAddrText(e.target.value)} /></label>
        <button disabled={need} onClick={() => device("set_addr")}>设置地址</button>
        <span className="hint">仅进入配置模式与改地址需要配置模式，IO/PWM/ADC 操作始终为正常模式</span>
      </div>
      <h4>多功能通道 CH1–CH4（IO / PWM / ADC）</h4>
      <div className="card-grid">
        {[0, 1, 2, 3].map((ch) => (
          <div key={ch} className={`card ${modes[ch] === 2 && pwmOn[ch] ? "on" : ""}`}>
            <div className="card-title">
              CH{ch + 1}
              <select value={modes[ch]} disabled={need} onChange={(e) => setMode(ch, Number(e.target.value))}>
                {MODE_NAMES.map((n, m) => <option key={m} value={m}>{n}</option>)}
              </select>
            </div>
            {modes[ch] === 1 && (
              <>
                <div className="row">
                  <button className={dirs[ch] === 0 ? "primary" : ""} disabled={need} onClick={() => ioCfg(ch, 0)}>输入</button>
                  <button className={dirs[ch] === 1 ? "primary" : ""} disabled={need} onClick={() => ioCfg(ch, 1)}>输出</button>
                  <Lv ch={ch} />
                </div>
                {dirs[ch] === 1
                  ? <div className="row">
                      <button disabled={need} onClick={() => ioWrite(ch, true)}>输出高</button>
                      <button disabled={need} onClick={() => ioWrite(ch, false)}>输出低</button>
                    </div>
                  : <div className="row"><button disabled={need} onClick={() => ioRead(ch)}>读取电平</button></div>}
              </>
            )}
            {modes[ch] === 2 && (
              <>
                <div className="row">
                  <label>频率 <input className="num" type="number" min={1} value={freqs[ch]}
                    onChange={(e) => setFreqs((p) => { const n = [...p]; n[ch] = Math.max(1, Number(e.target.value) || 1); return n; })} /> Hz</label>
                </div>
                <div className="row">
                  <label>占空 <input className="num" type="number" min={0} max={100} value={dutys[ch]}
                    onChange={(e) => setDutys((p) => { const n = [...p]; n[ch] = Math.min(100, Math.max(0, Number(e.target.value) || 0)); return n; })} /> %</label>
                </div>
                <div className="row">
                  <button className={pwmOn[ch] ? "danger" : "primary"} disabled={need} onClick={() => pwm(ch, !pwmOn[ch])}>
                    {pwmOn[ch] ? "停止" : "启动"}
                  </button>
                </div>
              </>
            )}
            {modes[ch] === 3 && (
              <div className="row adc">
                <button disabled={need} onClick={() => void run(async () => {
                  const i = idxRef.current;
                  if (i === null) return;
                  const v = await api.exioAdcGet(i, ch, addr);
                  setAdcs((p) => { const n = [...p]; n[ch] = v; return n; });
                })}>读取</button>
                <span className="adc-val">{adcs[ch] ? `${adcs[ch].millivolt} mV` : "—"}</span>
              </div>
            )}
            {modes[ch] === 0 && <div className="card-state hint">选择模式后可用</div>}
          </div>
        ))}
      </div>
      <div className="row">
        <label><input type="checkbox" checked={autoAdc} disabled={need} onChange={(e) => setAutoAdc(e.target.checked)} /> 自动轮询 ADC 通道（800ms）</label>
      </div>
      <h4>普通通道 CH5–CH8（GPIO）</h4>
      <div className="card-grid">
        {[4, 5, 6, 7].map((ch) => (
          <div key={ch} className="card">
            <div className="card-title">CH{ch + 1}</div>
            <div className="row">
              <button className={dirs[ch] === 0 ? "primary" : ""} disabled={need} onClick={() => ioCfg(ch, 0)}>输入</button>
              <button className={dirs[ch] === 1 ? "primary" : ""} disabled={need} onClick={() => ioCfg(ch, 1)}>输出</button>
              <Lv ch={ch} />
            </div>
            {dirs[ch] === 1
              ? <div className="row">
                  <button disabled={need} onClick={() => ioWrite(ch, true)}>输出高</button>
                  <button disabled={need} onClick={() => ioWrite(ch, false)}>输出低</button>
                </div>
              : <div className="row"><button disabled={need} onClick={() => ioRead(ch)}>读取电平</button></div>}
          </div>
        ))}
      </div>
      {err && <div className="error">{err}</div>}
    </section>
  );
}

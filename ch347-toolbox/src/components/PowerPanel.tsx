import { useEffect, useRef, useState } from "react";
import { useSyncExternalStore } from "react";
import { api } from "../api";
import type { BoardStatus, ExioOutState } from "../api";
import { getState, subscribe } from "../deviceStore";

/** 电源与复位控制：对外 3.3V/5V（SY6280AAC）、板载 STM32 BOOT/RST、对外 MCU RstO/BootO（极性/驱动可配） */
export default function PowerPanel() {
  const s = useSyncExternalStore(subscribe, getState);
  const [st, setSt] = useState<BoardStatus | null>(null);
  const [out, setOut] = useState<ExioOutState | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const idx = s.connectedIndex;
  const idxRef = useRef<number | null>(null);
  idxRef.current = idx;

  useEffect(() => {
    setSt(null);
    setOut(null);
    if (idx === null) return;
    let alive = true;
    const tick = async () => {
      const i = idxRef.current;
      if (i === null || !alive) return;
      try { setSt(await api.boardStatus(i)); setErr(null); } catch (e) { setErr(String(e)); }
      try { setOut(await api.exioOutGet(i)); } catch { setOut(null); }
    };
    void tick();
    const t = window.setInterval(tick, 1000);
    return () => { alive = false; window.clearInterval(t); };
  }, [idx]);

  async function power(rail: "3v3" | "5v", on: boolean) {
    const i = idxRef.current;
    if (i === null) return;
    try {
      setSt(await api.powerSet(i, rail === "3v3" ? on : null, rail === "5v" ? on : null));
      setErr(null);
    } catch (e) { setErr(String(e)); }
  }

  async function boot(level: boolean) {
    const i = idxRef.current;
    if (i === null) return;
    try { await api.stm32BootSet(i, level); setSt(await api.boardStatus(i)); setErr(null); } catch (e) { setErr(String(e)); }
  }

  async function resetStm32() {
    const i = idxRef.current;
    if (i === null) return;
    try { await api.stm32ResetPulse(i); setSt(await api.boardStatus(i)); setErr(null); } catch (e) { setErr(String(e)); }
  }

  async function forceBootloader() {
    const i = idxRef.current;
    if (i === null) return;
    try {
      await api.stm32EnterBootloader(i);
      setSt(await api.boardStatus(i));
      setErr(null);
    } catch (e) { setErr(String(e)); }
  }

  async function runFirmware() {
    const i = idxRef.current;
    if (i === null) return;
    try {
      await api.stm32RunFirmware(i);
      setSt(await api.boardStatus(i));
      setErr(null);
    } catch (e) { setErr(String(e)); }
  }

  /** 语义化输出：active=true 输出有效电平，false 输出无效电平（按极性换算成物理电平） */
  async function outSet(kind: "rst" | "boot", active: boolean) {
    const i = idxRef.current;
    if (i === null || !out) return;
    const activeLow = kind === "rst" ? out.rst_active_low : out.boot_active_low;
    const level = active ? !activeLow : activeLow;
    try {
      await api.exioOutSet(i, kind === "rst" ? level : null, kind === "boot" ? level : null);
      setOut(await api.exioOutGet(i));
      setErr(null);
    } catch (e) { setErr(String(e)); }
  }

  async function outResetPulse() {
    const i = idxRef.current;
    if (i === null) return;
    try {
      await api.exioOutResetPulse(i);
      setOut(await api.exioOutGet(i));
      setErr(null);
    } catch (e) { setErr(String(e)); }
  }

  /** 改极性后立即把该线置回无效电平（=activeLow），避免目标板被意外按在复位/Boot 里；不用 outSet——它读的旧状态是按旧极性算的 */
  async function outPolarity(kind: "rst" | "boot", activeLow: boolean) {
    const i = idxRef.current;
    if (i === null || !out) return;
    try {
      await api.exioOutConfig(i, kind === "rst" ? { rstActiveLow: activeLow } : { bootActiveLow: activeLow });
      await api.exioOutSet(i, kind === "rst" ? activeLow : null, kind === "boot" ? activeLow : null);
      setOut(await api.exioOutGet(i));
      setErr(null);
    } catch (e) { setErr(String(e)); }
  }

  async function outDrive(kind: "rst" | "boot", od: boolean) {
    const i = idxRef.current;
    if (i === null) return;
    try {
      await api.exioOutConfig(i, kind === "rst" ? { rstOd: od } : { bootOd: od });
      setOut(await api.exioOutGet(i));
      setErr(null);
    } catch (e) { setErr(String(e)); }
  }

  const need = idx === null;
  const exioDown = out === null;

  return (
    <section className="panel">
      <h3>电源与控制 {need && <span className="badge warn">请先在右上角连接设备</span>}</h3>
      <div className="card-grid">
        <div className={`card ${st?.pwr_3v3 ? "on" : ""}`}>
          <div className="card-title">对外 3.3V</div>
          <div className={`pin-dot ${st?.pwr_3v3 ? "hi" : "lo"}`} />
          <div className="card-state">{st ? (st.pwr_3v3 ? "已开启" : "已关闭") : "—"}</div>
          <div className="pin-btns">
            <button disabled={need} onClick={() => void power("3v3", true)}>开启</button>
            <button disabled={need} onClick={() => void power("3v3", false)}>关闭</button>
          </div>
        </div>
        <div className={`card ${st?.pwr_5v ? "on" : ""}`}>
          <div className="card-title">对外 5V</div>
          <div className={`pin-dot ${st?.pwr_5v ? "hi" : "lo"}`} />
          <div className="card-state">{st ? (st.pwr_5v ? "已开启" : "已关闭") : "—"}</div>
          <div className="pin-btns">
            <button disabled={need} onClick={() => void power("5v", true)}>开启</button>
            <button disabled={need} onClick={() => void power("5v", false)}>关闭</button>
          </div>
        </div>
      </div>
      <h4>板载 STM32</h4>
      <div className="row">
        <label>BOOT <span className="hint">（当前 {st ? (st.stm32_boot ? "高" : "低") : "—"}）</span></label>
        <button disabled={need} onClick={() => void boot(!st?.stm32_boot)}>切换 BOOT</button>
        <button disabled={need} onClick={() => void resetStm32()}>复位脉冲</button>
        <button className="primary" disabled={need} onClick={() => void forceBootloader()}>强制进入 Bootloader</button>
        <button disabled={need} onClick={() => void runFirmware()}>恢复运行</button>
      </div>
      <h4>对外部 MCU 控制（经 STM32 扩展）</h4>
      <div className="row">
        <label>
          Reset Out <span className={`pin-dot inline ${out?.rst_level ? "hi" : "lo"}`} />
          <span className="hint">（{out ? (out.rst_level !== out.rst_active_low ? "有效" : "释放") : "EXIO 离线"}）</span>
        </label>
        <select disabled={need || exioDown} value={out?.rst_active_low ? "low" : "high"} onChange={(e) => void outPolarity("rst", e.target.value === "low")}>
          <option value="low">低电平有效</option>
          <option value="high">高电平有效</option>
        </select>
        <select disabled={need || exioDown} value={out?.rst_od ? "od" : "pp"} onChange={(e) => void outDrive("rst", e.target.value === "od")}>
          <option value="pp">推挽</option>
          <option value="od">开漏</option>
        </select>
        <button disabled={need || exioDown} onClick={() => void outResetPulse()}>复位脉冲</button>
        <button disabled={need || exioDown} onClick={() => void outSet("rst", false)}>释放</button>
      </div>
      <div className="row">
        <label>
          Boot Out <span className={`pin-dot inline ${out?.boot_level ? "hi" : "lo"}`} />
          <span className="hint">（{out ? (out.boot_level !== out.boot_active_low ? "有效" : "无效") : "EXIO 离线"}）</span>
        </label>
        <select disabled={need || exioDown} value={out?.boot_active_low ? "low" : "high"} onChange={(e) => void outPolarity("boot", e.target.value === "low")}>
          <option value="low">低电平有效</option>
          <option value="high">高电平有效</option>
        </select>
        <select disabled={need || exioDown} value={out?.boot_od ? "od" : "pp"} onChange={(e) => void outDrive("boot", e.target.value === "od")}>
          <option value="pp">推挽</option>
          <option value="od">开漏</option>
        </select>
        <button disabled={need || exioDown} onClick={() => void outSet("boot", true)}>进 Boot</button>
        <button disabled={need || exioDown} onClick={() => void outSet("boot", false)}>退出 Boot</button>
      </div>
      <span className="hint">需板载 STM32 固件在线（I2C）；极性随目标板保存在本机，开漏建议用于低电平复位目标（避免影响其 SWD 烧录），配置在重新连接后自动应用</span>
      {err && <div className="error">{err}</div>}
    </section>
  );
}

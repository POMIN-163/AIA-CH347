import { useEffect, useRef, useState } from "react";
import { useSyncExternalStore } from "react";
import { api, GpioState } from "../api";
import { getState, subscribe } from "../deviceStore";

export default function GpioPanel() {
  const s = useSyncExternalStore(subscribe, getState);
  const [st, setSt] = useState<GpioState | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const idx = s.connectedIndex;
  const idxRef = useRef<number | null>(null);
  idxRef.current = idx;

  useEffect(() => {
    setSt(null);
    if (idx === null) return;
    let alive = true;
    const tick = async () => {
      const i = idxRef.current;
      if (i === null || !alive) return;
      try { setSt(await api.gpioGet(i)); setErr(null); } catch (e) { setErr(String(e)); }
    };
    void tick();
    const t = window.setInterval(tick, 500);
    return () => { alive = false; window.clearInterval(t); };
  }, [idx]);

  async function setPin(pin: number, out: boolean, high: boolean) {
    const i = idxRef.current;
    if (i === null) return;
    try {
      await api.gpioSet(i, 1 << pin, out ? 1 << pin : 0, out && high ? 1 << pin : 0);
      setSt(await api.gpioGet(i));
      setErr(null);
    } catch (e) {
      setErr(String(e));
    }
  }

  const need = idx === null;
  return (
    <section className="panel">
      <h3>GPIO {need && <span className="badge warn">请先在右上角连接设备</span>}</h3>
      <div className="gpio-grid">
        {Array.from({ length: 8 }, (_, pin) => {
          const isOut = st ? (st.dir >> pin) & 1 : 0;
          const isHigh = st ? (st.data >> pin) & 1 : 0;
          return (
            <div key={pin} className="gpio-pin">
              <div className={`pin-dot ${isHigh ? "hi" : "lo"}`} />
              <div className="pin-name">GPIO{pin}</div>
              <div className="pin-dir">{isOut ? "输出" : "输入"}</div>
              <div className="pin-lv">{isHigh ? "高" : "低"}</div>
              <div className="pin-btns">
                <button disabled={need} onClick={() => void setPin(pin, false, false)}>设为输入</button>
                <button disabled={need} onClick={() => void setPin(pin, true, false)}>输出低</button>
                <button disabled={need} onClick={() => void setPin(pin, true, true)}>输出高</button>
              </div>
            </div>
          );
        })}
      </div>
      {err && <div className="error">{err}</div>}
    </section>
  );
}

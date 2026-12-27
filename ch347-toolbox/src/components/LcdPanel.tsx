import { useRef, useState } from "react";
import { useSyncExternalStore } from "react";
import { open as openFileDialog } from "@tauri-apps/plugin-dialog";
import { api, isMock } from "../api";
import type { LcdPlayStats, LcdStats } from "../api";
import { getState, subscribe } from "../deviceStore";

const PALETTE: [string, string][] = [
  ["#FF0000", "红"], ["#00FF00", "绿"], ["#0000FF", "蓝"],
  ["#FFFFFF", "白"], ["#000000", "黑"], ["#FFFF00", "黄"],
  ["#00FFFF", "青"], ["#FF00FF", "品红"],
];

/** 板载 LCD：1.47" ST7789 172×320，CH347 SPI 60MHz + GPIO0=背光 / GPIO3=DC（RST 悬空） */
export default function LcdPanel() {
  const s = useSyncExternalStore(subscribe, getState);
  const idx = s.connectedIndex;
  const idxRef = useRef<number | null>(null);
  idxRef.current = idx;
  const [inited, setInited] = useState(false);
  const [busy, setBusy] = useState<"init" | "fill" | "image" | "gif" | null>(null);
  const [stats, setStats] = useState<{ action: string } & LcdStats | null>(null);
  const [gifStats, setGifStats] = useState<LcdPlayStats | null>(null);
  const [color, setColor] = useState("#00FF00");
  const [path, setPath] = useState("");
  const [gifPath, setGifPath] = useState("");
  const [loops, setLoops] = useState(1);
  const [err, setErr] = useState<string | null>(null);
  const need = idx === null;

  async function run(action: "init" | "fill" | "image" | "gif", fn: () => Promise<LcdStats | null>) {
    setBusy(action);
    setErr(null);
    try {
      const r = await fn();
      if (r) setStats({ action: action === "fill" ? "纯色填充" : "图片显示", ...r });
      else setStats(null);
      setErr(null);
    } catch (e) { setErr(String(e)); } finally { setBusy(null); }
  }

  return (
    <section className="panel">
      <h3>板载 LCD（1.47" ST7789 · 172×320 · RGB565） {need && <span className="badge warn">请先在右上角连接设备</span>}</h3>
      <div className="row">
        <button className="primary" disabled={need || busy !== null} onClick={() => void run("init", async () => {
          const i = idxRef.current;
          if (i === null) return null;
          await api.lcdInit(i);
          setInited(true);
          return null;
        })}>{busy === "init" ? "初始化中…" : "初始化 LCD"}</button>
        <span className={`badge ${inited ? "ok-badge" : ""}`}>{inited ? "已初始化" : "未初始化"}</span>
        <span className="hint">SPI 60MHz Mode3 · GPIO0=背光 GPIO3=DC · 首次使用或重新连接后需初始化</span>
      </div>
      <h4>纯色填充</h4>
      <div className="row">
        {PALETTE.map(([c, name]) => (
          <button key={c} className={`swatch ${color === c ? "sel" : ""}`} style={{ background: c }} disabled={need || busy !== null}
            title={c} onClick={() => setColor(c)}>{name}</button>
        ))}
        <label>自定义 <input type="color" value={color} onChange={(e) => setColor(e.target.value)} /></label>
        <span className="adc-val">{color.toUpperCase()}</span>
        <button disabled={need || busy !== null} onClick={() => void run("fill", async () => {
          const i = idxRef.current;
          if (i === null) throw new Error("设备未连接");
          return api.lcdFill(i, color);
        })}>{busy === "fill" ? "填充中…" : "填充整屏"}</button>
      </div>
      <h4>图片显示（自动缩放至 172×320）</h4>
      <div className="row">
        <label className="grow">路径
          <input value={path} placeholder="PNG / JPEG / BMP 路径" onChange={(e) => setPath(e.target.value)} />
        </label>
        <button onClick={() => {
          if (isMock) { setPath("demo.png"); return; }
          void openFileDialog({
            title: "选择图片",
            filters: [{ name: "图片", extensions: ["png", "jpg", "jpeg", "bmp"] }],
          }).then((picked) => {
            if (typeof picked === "string") setPath(picked);
          }).catch((e) => setErr(String(e)));
        }}>浏览…</button>
        <button className="primary" disabled={need || busy !== null || !path.trim()} onClick={() => void run("image", async () => {
          const i = idxRef.current;
          if (i === null) throw new Error("设备未连接");
          return api.lcdImage(i, path.trim());
        })}>{busy === "image" ? "发送中…" : "显示图片"}</button>
      </div>
      <h4>GIF 动图播放（预解码后逐帧整屏推送，约 18fps）</h4>
      <div className="row">
        <label className="grow">路径
          <input value={gifPath} placeholder="GIF 路径" onChange={(e) => setGifPath(e.target.value)} />
        </label>
        <label>循环 <input type="number" min={1} max={100} value={loops}
          onChange={(e) => setLoops(Math.max(1, Math.min(100, Number(e.target.value) || 1)))} style={{ width: "4em" }} /></label>
        <button onClick={() => {
          if (isMock) { setGifPath("demo.gif"); return; }
          void openFileDialog({
            title: "选择 GIF",
            filters: [{ name: "动图", extensions: ["gif"] }],
          }).then((picked) => {
            if (typeof picked === "string") setGifPath(picked);
          }).catch((e) => setErr(String(e)));
        }}>浏览…</button>
        <button className="primary" disabled={need || busy !== null || !gifPath.trim()} onClick={() => void run("gif", async () => {
          const i = idxRef.current;
          if (i === null) throw new Error("设备未连接");
          const r = await api.lcdPlayGif(i, gifPath.trim(), loops, 60);
          setGifStats(r);
          return null;
        })}>{busy === "gif" ? "播放中（可停止）…" : "播放 GIF"}</button>
        <button disabled={busy !== "gif"} onClick={() => void api.lcdStopPlay().catch((e) => setErr(String(e)))}>停止</button>
      </div>
      {gifStats && <div className="row ok">GIF {gifStats.aborted ? "已中止" : "播放完成"} · {gifStats.frames} 帧 / {gifStats.loops_done} 循环 · 耗时 {gifStats.duration_ms}ms</div>}
      {stats && <div className="row ok">{stats.action}完成 · 耗时 {stats.duration_ms}ms</div>}
      {err && <div className="error">{err}</div>}
    </section>
  );
}

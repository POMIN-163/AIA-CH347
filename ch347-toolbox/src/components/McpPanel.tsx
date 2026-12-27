import { useEffect, useState } from "react";
import { api, isMock, McpStatus } from "../api";

export default function McpPanel() {
  const [st, setSt] = useState<McpStatus | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const [copied, setCopied] = useState("");

  useEffect(() => {
    void api.mcpStatus().then(setSt).catch((e) => setErr(String(e)));
  }, []);

  async function start() {
    setErr(null);
    try { setSt(await api.mcpStart()); } catch (e) { setErr(String(e)); }
  }
  async function stop() {
    setErr(null);
    try { setSt(await api.mcpStop()); } catch (e) { setErr(String(e)); }
  }
  async function rotate() {
    setErr(null);
    try { setSt(await api.mcpRotateToken()); } catch (e) { setErr(String(e)); }
  }
  async function copy(text: string, tag: string) {
    try {
      await navigator.clipboard.writeText(text);
      setCopied(tag);
      setTimeout(() => setCopied(""), 1500);
    } catch { /* 无剪贴板权限 */ }
  }

  const clientConfig = st?.running
    ? JSON.stringify(
        { mcpServers: { ch347: { type: "http", url: st.url, headers: { Authorization: `Bearer ${st.token}` } } } },
        null, 2,
      )
    : "";

  return (
    <section className="panel mcp-panel">
      <h3>
        MCP 服务
        <span className={`dot ${st?.running ? "on" : "off"}`} />
        {st === null ? "加载中…" : st.running ? "运行中" : "已停止"}
      </h3>
      <p className="hint">
        启动后，外部 AI Agent 可通过本机 HTTP 端点操作 CH347 硬件（UART / I2C / SPI / GPIO）。
        访问密钥只交给可信客户端。
      </p>
      <div className="row">
        {st?.running
          ? <button className="danger" onClick={() => void stop()}>停止服务</button>
          : <button className="primary" disabled={st === null} onClick={() => void start()}>启动服务</button>}
        {st?.running && <button onClick={() => void rotate()}>轮换密钥</button>}
      </div>

      {st?.running && (
        <>
          <div className="kv">
            <span className="k">端点</span>
            <code>{st.url}</code>
            <button onClick={() => void copy(st.url, "url")}>{copied === "url" ? "已复制" : "复制"}</button>
          </div>
          <div className="kv">
            <span className="k">密钥</span>
            <code className="token">{st.token}</code>
            <button onClick={() => void copy(st.token, "token")}>{copied === "token" ? "已复制" : "复制"}</button>
          </div>
          <div className="kv col">
            <span className="k">
              Agent 客户端配置
              <button className="inline" onClick={() => void copy(clientConfig, "cfg")}>
                {copied === "cfg" ? "已复制" : "复制配置"}
              </button>
            </span>
            <pre>{clientConfig}</pre>
          </div>
        </>
      )}
      {isMock && st?.running && (
        <p className="hint warn">浏览器模拟模式：此端点仅为演示数据，真实服务需运行桌面应用。</p>
      )}
      {err && <div className="error">{err}</div>}
    </section>
  );
}

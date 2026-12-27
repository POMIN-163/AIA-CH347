import { useSyncExternalStore } from "react";
import { connect, disconnect, getState, rescan, subscribe } from "./deviceStore";
import "./App.css";
import UartPanel from "./components/UartPanel";
import I2cPanel from "./components/I2cPanel";
import SpiPanel from "./components/SpiPanel";
import GpioPanel from "./components/GpioPanel";
import McpPanel from "./components/McpPanel";
import SwdPanel from "./components/SwdPanel";
import PowerPanel from "./components/PowerPanel";
import ExioPanel from "./components/ExioPanel";
import LcdPanel from "./components/LcdPanel";
import { isMock } from "./api";
import { useState } from "react";

function TopBar() {
  const s = useSyncExternalStore(subscribe, getState);
  return (
    <header className="topbar">
      <span className="logo">AIA-CH347 Debugger</span>
      {isMock && <span className="badge mock">浏览器模拟</span>}
      <span className={`dot ${s.online ? "on" : "off"}`} />
      {s.online ? (
        <>
          <span className="serial">{s.connectedSerial}</span>
          <button onClick={() => void disconnect()}>断开</button>
        </>
      ) : (
        <select
          defaultValue=""
          onChange={(e) => e.target.value !== "" && void connect(Number(e.target.value))}
        >
          <option value="">{s.scanning ? "扫描中…" : "选择设备连接"}</option>
          {s.devices.map((d) => (
            <option key={d.index} value={d.index}>
              #{d.index} {d.chip_type_name} {d.serial_number} ({d.func_desc || `IF${d.if_num}`})
            </option>
          ))}
        </select>
      )}
      <button onClick={() => void rescan()} disabled={s.scanning}>刷新</button>
      <span className="spacer" />
      {s.lastError && <span className="error">{s.lastError}</span>}
    </header>
  );
}

const TABS = [
  { id: "pwr", label: "电源/控制" },
  { id: "exio", label: "扩展IO" },
  { id: "lcd", label: "LCD" },
  { id: "uart", label: "UART" },
  { id: "i2c", label: "I2C" },
  { id: "spi", label: "SPI" },
  { id: "gpio", label: "GPIO" },
  { id: "swd", label: "SWD" },
  { id: "mcp", label: "MCP" },
] as const;

type TabId = (typeof TABS)[number]["id"];

export default function App() {
  const [tab, setTab] = useState<TabId>("pwr");
  return (
    <div className="app">
      <TopBar />
      <nav className="tabs">
        {TABS.map((t) => (
          <button key={t.id} className={tab === t.id ? "active" : ""} onClick={() => setTab(t.id)}>
            {t.label}
          </button>
        ))}
      </nav>
      <main>
        {tab === "pwr" && <PowerPanel />}
        {tab === "exio" && <ExioPanel />}
        {tab === "lcd" && <LcdPanel />}
        {tab === "uart" && <UartPanel />}
        {tab === "i2c" && <I2cPanel />}
        {tab === "spi" && <SpiPanel />}
        {tab === "gpio" && <GpioPanel />}
        {tab === "swd" && <SwdPanel />}
        {tab === "mcp" && <McpPanel />}
      </main>
    </div>
  );
}

/** Tauri invoke 封装 + 浏览器 mock（无 Tauri 环境时自动启用，便于开发自测） */

export interface DeviceInfo {
  index: number;
  serial_number: string;
  chip_type: number;
  chip_type_name: string;
  usb_class: number;
  func_type: number;
  chip_mode: number;
  if_num: number;
  func_desc: string;
  product: string;
}

export interface GpioState { dir: number; data: number }

export interface ComPortInfo {
  name: string;
  description: string;
  vid: number | null;
  pid: number | null;
  is_ch347: boolean;
}

export interface McpStatus { running: boolean; port: number; url: string; token: string }

export interface SwdResult {
  success: boolean;
  exit_code: number | null;
  duration_ms: number;
  log: string;
}

export interface BoardStatus {
  pwr_3v3: boolean;
  pwr_5v: boolean;
  stm32_boot: boolean;
  stm32_rst: boolean;
  lcd_bl: boolean;
  lcd_dc: boolean;
}

export interface ExioInfo { online: boolean; addr: number; cfg_mode: boolean }
export interface ExioIoLevel { ch: number; level: boolean }
export interface ExioAdc { ch: number; raw: number; millivolt: number }
/** 对外 Rst/Boot Out 真实状态（ODR/IDR/驱动类型）+ 本地极性配置 */
export interface ExioOutState {
  rst_output: boolean;
  boot_output: boolean;
  rst_level: boolean;
  boot_level: boolean;
  rst_od: boolean;
  boot_od: boolean;
  rst_active_low: boolean;
  boot_active_low: boolean;
}
export interface LcdStats { duration_ms: number }
export interface LcdPlayStats { frames: number; loops_done: number; duration_ms: number; aborted: boolean }

import { invoke as tauriInvoke } from "@tauri-apps/api/core";

type Invoke = (cmd: string, args?: Record<string, unknown>) => Promise<unknown>;

const hasTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

// ---------------- mock ----------------
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));
const hex = (b: Uint8Array) => Array.from(b, (x) => x.toString(16).padStart(2, "0").toUpperCase()).join("");
const unhex = (s: string) => {
  const c = s.replace(/\s+/g, "");
  const out = new Uint8Array(c.length / 2);
  for (let i = 0; i < out.length; i++) out[i] = parseInt(c.substr(i * 2, 2), 16);
  return out;
};

function makeMock(): Invoke {
  const simDevice: DeviceInfo = {
    index: 0, serial_number: "SIM-0001ABCD", chip_type: 2, chip_type_name: "CH347F",
    usb_class: 3, func_type: 0, chip_mode: 4, if_num: 0, func_desc: "SIM-UART0", product: "CH347 SIM",
  };
  const simCom: ComPortInfo[] = [
    { name: "COM3", description: "USB-SERIAL CH347 (UART0)", vid: 0x1a86, pid: 0x55db, is_ch347: true },
    { name: "COM4", description: "USB-SERIAL CH347 (UART1)", vid: 0x1a86, pid: 0x55db, is_ch347: true },
  ];
  const comBuf: Record<string, string[]> = { COM3: [], COM4: [] };
  let gpioDir = 0b0000_0000, gpioData = 0b1010_1010;
  const randHex = (n: number) => Array.from({ length: n }, () => "0123456789abcdef"[Math.floor(Math.random() * 16)]).join("");
  const mcpMock = { running: false, token: randHex(48) };
  const swdTargets = ["target/stm32f1x.cfg", "target/stm32f4x.cfg", "target/stm32g4x.cfg", "target/gd32vf103.cfg", "target/nrf52.cfg", "target/rp2040.cfg"];
  // AIA Debugger 模拟状态
  const board = { pwr3v3: false, pwr5v: false, boot: false, rst: true, lcdBl: true, lcdDc: true };
  const exio = { online: true, addr: 0x6f, cfgMode: false, modes: [0, 0, 0, 0, 1, 1, 1, 1], dirs: [0, 0, 0, 0, 1, 1, 1, 1], levels: [0, 0, 0, 0, 1, 0, 1, 0], adcBase: [1200, 2000, 2800, 330], rstOut: true, bootOut: false };
  const exioOut = { rstOd: false, bootOd: false, rstActiveLow: true, bootActiveLow: false };
  const boardJson = () => ({ pwr_3v3: board.pwr3v3, pwr_5v: board.pwr5v, stm32_boot: board.boot, stm32_rst: board.rst, lcd_bl: board.lcdBl, lcd_dc: board.lcdDc });
  let lcdInited = false;
  const mcpStatusJson = () => ({
    running: mcpMock.running,
    port: 4445,
    url: mcpMock.running ? "http://127.0.0.1:4445/mcp" : "",
    token: mcpMock.running ? mcpMock.token : "",
  });
  return async (cmd, args) => {
    await sleep(30);
    switch (cmd) {
      case "ch347_list_devices":
        return [simDevice];
      case "ch347_open":
        return simDevice;
      case "ch347_close":
      case "ch347_start_notify":
      case "i2c_set_speed":
      case "spi_init":
        return null;
      case "com_list":
        return simCom;
      case "com_open":
      case "com_close":
        return null;
      case "com_write": {
        const port = String(args?.port ?? "");
        const bytes = unhex(String(args?.dataHex ?? ""));
        if (!comBuf[port]) comBuf[port] = [];
        comBuf[port].push(hex(bytes));
        return bytes.length;
      }
      case "com_read": {
        // 模拟环回：写出的数据 200ms 后可读回
        const port = String(args?.port ?? "");
        await sleep(200);
        const chunk = comBuf[port]?.shift();
        return chunk ?? "";
      }
      case "i2c_transfer": {
        const devAddr = Number(args?.devAddr ?? 0);
        const w = unhex(String(args?.writeHex ?? ""));
        const readLen = Number(args?.readLen ?? 0);
        // 模拟总线上仅 0x50 (EEPROM) 应答，其余地址 NACK
        if (devAddr !== 0x50) throw new Error("I2C 无应答 (NACK)");
        if (readLen > 0) return hex(new Uint8Array(readLen).map((_, i) => 0xA0 + ((w[0] ?? 0) + i)));
        return "";
      }
      case "spi_transfer": {
        const readLen = Number(args?.readLen ?? 0);
        return hex(new Uint8Array(readLen).map((_, i) => (0x90 + i) & 0xff));
      }
      case "gpio_get":
        return { dir: gpioDir, data: gpioData };
      case "gpio_set":
        if (typeof args?.dirOut === "number" && typeof args?.dataOut === "number") {
          const en = Number(args?.enable ?? 0);
          gpioDir = (gpioDir & ~en) | (Number(args?.dirOut) & en);
          gpioData = (gpioData & ~en) | (Number(args?.dataOut) & en);
        }
        return null;
      case "mcp_status":
        return mcpStatusJson();
      case "mcp_start":
        mcpMock.running = true;
        return mcpStatusJson();
      case "mcp_stop":
        mcpMock.running = false;
        return mcpStatusJson();
      case "mcp_rotate_token":
        mcpMock.token = randHex(48);
        return mcpStatusJson();
      case "swd_targets":
        return swdTargets;
      case "swd_detect":
        await sleep(500);
        return {
          success: true, exit_code: 0, duration_ms: 480,
          log: "Open On-Chip Debugger (SIM)\nInfo : CH347 SWD mode enabled\nInfo : CH347 open success\n    Target         Type   Endian            State\n 0* stm32f1x.cpu    cortex_m3 little           halted",
        };
      case "swd_flash":
        await sleep(800);
        return {
          success: true, exit_code: 0, duration_ms: 760,
          log: "Open On-Chip Debugger (SIM)\nInfo : CH347 SWD mode enabled\n** Programming Started\n** Programming Finished\n** Verified OK\n** Resetting Target",
        };
      // ---------- AIA Debugger ----------
      case "board_status":
        return boardJson();
      case "power_set":
        if (args?.rail3v3 !== undefined && args?.rail3v3 !== null) board.pwr3v3 = !!args.rail3v3;
        if (args?.rail5v !== undefined && args?.rail5v !== null) board.pwr5v = !!args.rail5v;
        return boardJson();
      case "stm32_boot_set":
        board.boot = !!args?.level;
        return null;
      case "stm32_reset_pulse":
        await sleep(120);
        return null;
      case "stm32_enter_bootloader":
        board.boot = true;
        await sleep(120);
        return null;
      case "stm32_run_firmware":
        board.boot = false;
        await sleep(120);
        return null;
      case "stm32_flash_onboard":
        await sleep(900);
        return {
          success: true, exit_code: 0, duration_ms: 880,
          log: "[一键烧录] BOOT=1 → RST 复位\nOpen On-Chip Debugger (SIM)\nInfo : CH347 SWD mode enabled\n** Programming Started\n** Programming Finished\n** Verified OK\n[一键烧录] BOOT=0 → 复位运行",
        };
      case "exio_online":
        return { online: exio.online, addr: args?.addr ?? exio.addr, cfg_mode: exio.cfgMode };
      case "exio_set_mode": {
        const ch = Number(args?.ch ?? 0);
        exio.modes[ch] = Number(args?.mode ?? 0);
        return null;
      }
      case "exio_io_config": {
        const ch = Number(args?.ch ?? 0);
        exio.dirs[ch] = Number(args?.inout ?? 0);
        return null;
      }
      case "exio_io_write": {
        const ch = Number(args?.ch ?? 0);
        exio.levels[ch] = args?.out ? 1 : 0;
        return null;
      }
      case "exio_io_read": {
        const ch = Number(args?.ch ?? 0);
        return { ch, level: exio.levels[ch] === 1 };
      }
      case "exio_pwm_set":
        return null;
      case "exio_adc_get": {
        const ch = Number(args?.ch ?? 0);
        const raw = exio.adcBase[ch % 4] + Math.floor(Math.random() * 60);
        return { ch, raw, millivolt: Math.round((raw / 4096) * 3300) };
      }
      case "exio_out_set": {
        if (args?.rst !== undefined && args?.rst !== null) exio.rstOut = !!args.rst;
        if (args?.boot !== undefined && args?.boot !== null) exio.bootOut = !!args.boot;
        return null;
      }
      case "exio_out_config": {
        if (args?.rstOd !== undefined && args?.rstOd !== null) exioOut.rstOd = !!args.rstOd;
        if (args?.bootOd !== undefined && args?.bootOd !== null) exioOut.bootOd = !!args.bootOd;
        if (args?.rstActiveLow !== undefined && args?.rstActiveLow !== null) exioOut.rstActiveLow = !!args.rstActiveLow;
        if (args?.bootActiveLow !== undefined && args?.bootActiveLow !== null) exioOut.bootActiveLow = !!args.bootActiveLow;
        return null;
      }
      case "exio_out_get": {
        return {
          rst_output: exio.rstOut, boot_output: exio.bootOut,
          rst_level: exio.rstOut, boot_level: exio.bootOut,
          rst_od: exioOut.rstOd, boot_od: exioOut.bootOd,
          rst_active_low: exioOut.rstActiveLow, boot_active_low: exioOut.bootActiveLow,
        };
      }
      case "exio_out_reset_pulse": {
        await sleep(120);
        exio.rstOut = exioOut.rstActiveLow;
        return null;
      }
      case "exio_device":
        if (args?.action === "cfgmode") { exio.cfgMode = true; return { online: true, addr: exio.addr, cfg_mode: true }; }
        if (args?.action === "exit_cfgmode") { exio.cfgMode = false; return { online: true, addr: exio.addr, cfg_mode: false }; }
        if (args?.action === "reset") { exio.cfgMode = false; return { online: exio.online, addr: exio.addr, cfg_mode: false }; }
        if (args?.action === "set_addr") { exio.addr = Number(args?.newAddr ?? exio.addr); return { online: exio.online, addr: exio.addr, cfg_mode: false }; }
        throw new Error(`mock: unknown action ${args?.action}`);
      case "exio_saved_addr":
        return exio.addr === 0x6f ? null : exio.addr;
      case "lcd_init":
        await sleep(300);
        lcdInited = true;
        return null;
      case "lcd_fill": {
        if (!lcdInited) throw new Error("LCD 未初始化（先执行 lcd_init）");
        await sleep(60);
        return { duration_ms: 55 };
      }
      case "lcd_image": {
        if (!lcdInited) throw new Error("LCD 未初始化（先执行 lcd_init）");
        await sleep(250);
        return { duration_ms: 240 };
      }
      case "lcd_show": {
        await sleep(200);
        return { duration_ms: 190 };
      }
      case "lcd_play_gif": {
        if (!lcdInited) throw new Error("LCD 未初始化（先执行 lcd_init）");
        const loops = (args?.loops as number) || 1;
        await sleep(Math.min(400 * loops, 2500));
        return { frames: 36 * loops, loops_done: loops, duration_ms: 1800 * loops, aborted: false };
      }
      case "lcd_stop_play":
        return true;
      default:
        throw new Error(`mock: unknown command ${cmd}`);
    }
  };
}

const invokeImpl: Invoke = hasTauri
  ? (cmd, args) => tauriInvoke(cmd, args)
  : makeMock();
export const isMock = !hasTauri;

export function call<T = void>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  return invokeImpl(cmd, args) as Promise<T>;
}

// ---------------- 高层 API ----------------
export const api = {
  listDevices: () => call<DeviceInfo[]>("ch347_list_devices"),
  open: (index: number) => call<DeviceInfo>("ch347_open", { index }),
  close: (index: number) => call<void>("ch347_close", { index }),
  startNotify: () => call<void>("ch347_start_notify"),
  comList: () => call<ComPortInfo[]>("com_list"),
  comOpen: (port: string, baud: number, parity: number, stopBits: number) =>
    call<void>("com_open", { port, baudRate: baud, parity, stopBits }),
  comClose: (port: string) => call<void>("com_close", { port }),
  comWrite: (port: string, dataHex: string) => call<number>("com_write", { port, dataHex }),
  comRead: (port: string, maxBytes: number) => call<string>("com_read", { port, maxBytes }),
  i2cSetSpeed: (index: number, mode: number) => call<void>("i2c_set_speed", { index, mode }),
  i2cTransfer: (index: number, devAddr: number, writeHex: string, readLen: number) =>
    call<string>("i2c_transfer", { index, devAddr, writeHex, readLen }),
  spiInit: (index: number, cfg: { mode: number; clock: number; byteOrder: number; freqHz?: number }) =>
    call<void>("spi_init", { index, cfg: { mode: cfg.mode, clock: cfg.clock, byte_order: cfg.byteOrder, freq_hz: cfg.freqHz } }),
  spiTransfer: (index: number, cs: number, writeHex: string, readLen: number) =>
    call<string>("spi_transfer", { index, cs, writeHex, readLen }),
  gpioGet: (index: number) => call<GpioState>("gpio_get", { index }),
  gpioSet: (index: number, enable: number, dirOut: number, dataOut: number) =>
    call<void>("gpio_set", { index, enable, dirOut, dataOut }),
  mcpStatus: () => call<McpStatus>("mcp_status"),
  mcpStart: () => call<McpStatus>("mcp_start"),
  mcpStop: () => call<McpStatus>("mcp_stop"),
  mcpRotateToken: () => call<McpStatus>("mcp_rotate_token"),
  swdTargets: () => call<string[]>("swd_targets"),
  swdDetect: (target: string, speedKhz?: number, transport?: string) =>
    call<SwdResult>("swd_detect", { target, speedKhz: speedKhz ?? null, transport: transport ?? null }),
  swdFlash: (opts: { target: string; firmware: string; verify?: boolean; reset?: boolean; speedKhz?: number; transport?: string; timeoutSecs?: number }) =>
    call<SwdResult>("swd_flash", {
      target: opts.target,
      firmware: opts.firmware,
      verify: opts.verify ?? true,
      reset: opts.reset ?? true,
      speedKhz: opts.speedKhz ?? null,
      transport: opts.transport ?? null,
      timeoutSecs: opts.timeoutSecs ?? null,
    }),
  // ---------- AIA Debugger ----------
  boardStatus: (index: number) => call<BoardStatus>("board_status", { index }),
  powerSet: (index: number, rail3v3: boolean | null, rail5v: boolean | null) =>
    call<BoardStatus>("power_set", { index, rail3v3, rail5v }),
  stm32BootSet: (index: number, level: boolean) => call<void>("stm32_boot_set", { index, level }),
  stm32ResetPulse: (index: number, lowMs?: number) => call<void>("stm32_reset_pulse", { index, lowMs: lowMs ?? null }),
  stm32EnterBootloader: (index: number) => call<void>("stm32_enter_bootloader", { index }),
  stm32RunFirmware: (index: number) => call<void>("stm32_run_firmware", { index }),
  stm32FlashOnboard: (index: number, firmware: string, verify?: boolean) =>
    call<SwdResult>("stm32_flash_onboard", { index, firmware, verify: verify ?? true }),
  exioOnline: (index: number, addr?: number) => call<ExioInfo>("exio_online", { index, addr: addr ?? null }),
  exioSetMode: (index: number, ch: number, mode: number, addr?: number) =>
    call<void>("exio_set_mode", { index, ch, mode, addr: addr ?? null }),
  exioIoConfig: (index: number, ch: number, inout: number, pull: number, addr?: number) =>
    call<void>("exio_io_config", { index, ch, inout, pull, addr: addr ?? null }),
  exioIoWrite: (index: number, ch: number, out: boolean, addr?: number) =>
    call<void>("exio_io_write", { index, ch, out, addr: addr ?? null }),
  exioIoRead: (index: number, ch: number, addr?: number) =>
    call<ExioIoLevel>("exio_io_read", { index, ch, addr: addr ?? null }),
  exioPwmSet: (index: number, ch: number, freqHz: number, duty: number, enable: boolean, addr?: number) =>
    call<void>("exio_pwm_set", { index, ch, freqHz, duty, enable, addr: addr ?? null }),
  exioAdcGet: (index: number, ch: number, addr?: number) =>
    call<ExioAdc>("exio_adc_get", { index, ch, addr: addr ?? null }),
  exioOutSet: (index: number, rst: boolean | null, boot: boolean | null, addr?: number) =>
    call<void>("exio_out_set", { index, rst, boot, addr: addr ?? null }),
  exioOutConfig: (index: number, cfg: { rstOd?: boolean | null; bootOd?: boolean | null; rstActiveLow?: boolean | null; bootActiveLow?: boolean | null }, addr?: number) =>
    call<void>("exio_out_config", {
      index,
      rstOd: cfg.rstOd ?? null,
      bootOd: cfg.bootOd ?? null,
      rstActiveLow: cfg.rstActiveLow ?? null,
      bootActiveLow: cfg.bootActiveLow ?? null,
      addr: addr ?? null,
    }),
  exioOutGet: (index: number, addr?: number) => call<ExioOutState>("exio_out_get", { index, addr: addr ?? null }),
  exioOutResetPulse: (index: number, lowMs?: number, addr?: number) =>
    call<void>("exio_out_reset_pulse", { index, lowMs: lowMs ?? null, addr: addr ?? null }),
  exioDevice: (index: number, action: "cfgmode" | "exit_cfgmode" | "reset" | "set_addr", newAddr?: number, addr?: number) =>
    call<ExioInfo>("exio_device", { index, action, newAddr: newAddr ?? null, addr: addr ?? null }),
  exioSavedAddr: () => call<number | null>("exio_saved_addr"),
  lcdInit: (index: number, freqHz?: number) => call<void>("lcd_init", { index, freqHz: freqHz ?? null }),
  lcdFill: (index: number, color: string) => call<LcdStats>("lcd_fill", { index, color }),
  lcdImage: (index: number, path: string) => call<LcdStats>("lcd_image", { index, path }),
  lcdShow: (index: number, name: string) => call<LcdStats>("lcd_show", { index, name }),
  lcdPlayGif: (index: number, path: string, loops?: number, maxSecs?: number) =>
    call<LcdPlayStats>("lcd_play_gif", { index, path, loops: loops ?? 1, maxSecs: maxSecs ?? 60 }),
  lcdStopPlay: () => call<boolean>("lcd_stop_play"),
};

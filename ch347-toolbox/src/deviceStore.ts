/** 设备状态机：参照原版 vO store 的订阅模型（枚举/连接/热插拔/自动重连） */
import { api, DeviceInfo } from "./api";

const LAST_KEY = "ch347.last-serial.v1";

export interface DeviceState {
  devices: DeviceInfo[];
  scanning: boolean;
  online: boolean;              // 主连接（SPI/I2C/GPIO 所用）
  connectedIndex: number | null;
  connectedSerial: string | null;
  preferredSerial: string | null; // localStorage 记忆
  sessionId: number;
  lastError: string | null;
}

let state: DeviceState = {
  devices: [],
  scanning: false,
  online: false,
  connectedIndex: null,
  connectedSerial: null,
  preferredSerial: localStorage.getItem(LAST_KEY),
  sessionId: 0,
  lastError: null,
};

const listeners = new Set<() => void>();
function set(patch: Partial<DeviceState>) {
  state = { ...state, ...patch };
  listeners.forEach((l) => l());
}
export function subscribe(l: () => void) {
  listeners.add(l);
  if (listeners.size === 1) {
    void rescan();
    void listenHotplug();
  }
  return () => listeners.delete(l);
}
export const getState = () => state;

async function listenHotplug() {
  await api.startNotify();
  const { listen } = await import("@tauri-apps/api/event").catch(() => ({ listen: null }));
  if (!listen) return;
  let t1: number | undefined;
  await listen<string>("ch347-device-changed", () => {
    clearTimeout(t1);
    t1 = window.setTimeout(() => void onHotplug(), 800);
  });
}

async function onHotplug() {
  const prev = state.connectedIndex;
  await rescan();
  if (prev === null) {
    // 离线时设备到来 → 尝试自动重连记忆的设备
    const target = state.devices.find((d) => d.serial_number === state.preferredSerial) ?? (state.devices.length === 1 ? state.devices[0] : null);
    if (target) void connect(target.index);
  } else if (state.online && !state.devices.some((d) => d.index === prev)) {
    set({ online: false, connectedIndex: null, connectedSerial: null, lastError: "设备已拔出，连接断开" });
  }
}

export async function rescan() {
  if (state.scanning) return;
  set({ scanning: true });
  try {
    const devices = await api.listDevices();
    set({ devices, lastError: null });
  } catch (e) {
    set({ devices: [], lastError: String(e) });
  } finally {
    set({ scanning: false });
  }
}

export async function connect(index: number) {
  try {
    const info = await api.open(index);
    localStorage.setItem(LAST_KEY, info.serial_number);
    set({
      online: true,
      connectedIndex: info.index,
      connectedSerial: info.serial_number,
      preferredSerial: info.serial_number,
      sessionId: state.sessionId + 1,
      lastError: null,
    });
  } catch (e) {
    set({ lastError: String(e) });
  }
}

export async function disconnect() {
  if (state.connectedIndex === null) return;
  await api.close(state.connectedIndex).catch(() => {});
  set({ online: false, connectedIndex: null, connectedSerial: null });
}

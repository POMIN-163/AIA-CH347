//! 串口访问：Windows 下 CH347 串口模式由系统枚举为 COMx（注册表补全友好名），
//! Linux 下为 /dev/ttyUSB*（udev 信息由 serialport 提供）；打开/读写路径完全一致
use serde::Serialize;
use serialport::{DataBits, Parity, SerialPort, StopBits};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub const WCH_VID: u16 = 0x1A86;

#[derive(Serialize, Clone)]
pub struct ComPortInfo {
    pub name: String,
    pub description: String,
    pub vid: Option<u16>,
    pub pid: Option<u16>,
    pub is_ch347: bool,
}

pub struct ComState {
    pub opened: Mutex<HashMap<String, Box<dyn SerialPort>>>,
}

impl ComState {
    pub fn new() -> Self {
        Self { opened: Mutex::new(HashMap::new()) }
    }
}

/// Windows 专用：注册表 Enum 树扫描 COM 口友好名称（如 "USB-SERIAL-A CH347 (COM13)"）
/// 原生 UTF-16 无编码问题、约 20ms、无子进程（不弹终端、不卡 UI），缓存 5 秒
#[cfg(windows)]
fn registry_com_names() -> HashMap<String, String> {
    static CACHE: std::sync::OnceLock<Mutex<Option<(std::time::Instant, HashMap<String, String>)>>> =
        std::sync::OnceLock::new();
    let cell = CACHE.get_or_init(|| Mutex::new(None));
    if let Ok(guard) = cell.lock() {
        if let Some((t, m)) = guard.as_ref() {
            if t.elapsed().as_secs() < 5 {
                return m.clone();
            }
        }
    }
    let mut map = HashMap::new();
    if let Ok(root) = winreg::RegKey::predef(winreg::enums::HKEY_LOCAL_MACHINE)
        .open_subkey(r"SYSTEM\CurrentControlSet\Enum")
    {
        for en in root.enum_keys().flatten() {
            let ek = match root.open_subkey(&en) { Ok(k) => k, Err(_) => continue };
            for dev in ek.enum_keys().flatten() {
                let dk = match ek.open_subkey(&dev) { Ok(k) => k, Err(_) => continue };
                for inst in dk.enum_keys().flatten() {
                    let ik = match dk.open_subkey(&inst) { Ok(k) => k, Err(_) => continue };
                    if let Ok(name) = ik.get_value::<String, _>("FriendlyName") {
                        let trimmed = name.trim().to_string();
                        if trimmed.ends_with(')') {
                            if let Some(start) = trimmed.rfind("(COM") {
                                map.insert(trimmed[start + 1..trimmed.len() - 1].to_string(), trimmed);
                            }
                        }
                    }
                }
            }
        }
    }
    if let Ok(mut guard) = cell.lock() {
        *guard = Some((std::time::Instant::now(), map.clone()));
    }
    map
}

pub fn list_ports() -> Result<Vec<ComPortInfo>, String> {
    let ports = serialport::available_ports().map_err(|e| e.to_string())?;
    // Windows：serialport 拿不到友好名时用注册表补全；Linux：udev 已随端口返回描述
    #[cfg(windows)]
    let com_names = registry_com_names();
    #[cfg(not(windows))]
    let com_names: HashMap<String, String> = HashMap::new();
    Ok(ports
        .into_iter()
        .map(|p| {
            let (description, vid, pid) = match &p.port_type {
                serialport::SerialPortType::UsbPort(info) => (
                    info.product.clone().unwrap_or_default(),
                    Some(info.vid),
                    Some(info.pid),
                ),
                serialport::SerialPortType::PciPort => (String::new(), None, None),
                serialport::SerialPortType::BluetoothPort => (String::new(), None, None),
                _ => (String::new(), None, None),
            };
            let description = if description.is_empty() {
                com_names.get(&p.port_name).cloned().unwrap_or_default()
            } else {
                description
            };
            let upper = description.to_uppercase();
            let is_ch347 = vid == Some(WCH_VID) || upper.contains("CH34");
            ComPortInfo { name: p.port_name, description, vid, pid, is_ch347 }
        })
        .collect())
}

fn map_parity(p: u8) -> Parity {
    match p { 1 => Parity::Odd, 2 => Parity::Even, _ => Parity::None }
}

fn map_stop_bits(s: u8) -> StopBits {
    if s == 2 { StopBits::Two } else { StopBits::One }
}

pub fn open_port(com: &ComState, port: &str, baud_rate: u32, parity: u8, stop_bits: u8) -> Result<(), String> {
    let sp = serialport::new(port, baud_rate)
        .data_bits(DataBits::Eight)
        .parity(map_parity(parity))
        .stop_bits(map_stop_bits(stop_bits))
        // 非阻塞读：前端 100ms 轮询
        .timeout(Duration::from_millis(0))
        .open()
        .map_err(|e| format!("打开 {port} 失败: {e}"))?;
    com.opened.lock().unwrap().insert(port.to_string(), sp);
    Ok(())
}

pub fn close_port(com: &ComState, port: &str) {
    com.opened.lock().unwrap().remove(port);
}

pub fn write_port(com: &ComState, port: &str, bytes: &[u8]) -> Result<(), String> {
    let mut guard = com.opened.lock().unwrap();
    let sp = guard.get_mut(port).ok_or_else(|| format!("串口 {port} 未打开"))?;
    sp.write_all(bytes).map_err(|e| format!("写入失败: {e}"))?;
    sp.flush().map_err(|e| format!("刷新失败: {e}"))
}

pub fn read_port(com: &ComState, port: &str, max_bytes: usize) -> Result<Vec<u8>, String> {
    let mut guard = com.opened.lock().unwrap();
    let sp = guard.get_mut(port).ok_or_else(|| format!("串口 {port} 未打开"))?;
    let mut buf = vec![0u8; max_bytes.max(1)];
    let n = match sp.read(&mut buf) {
        Ok(n) => n,
        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock || e.kind() == std::io::ErrorKind::TimedOut => 0,
        Err(e) => return Err(format!("读取失败: {e}")),
    };
    buf.truncate(n);
    Ok(buf)
}

// ---------- Tauri 命令 ----------

fn hex_to_bytes(hex: &str) -> Result<Vec<u8>, String> {
    let clean: String = hex.chars().filter(|c| !c.is_whitespace()).collect();
    if clean.len() % 2 != 0 {
        return Err("HEX 长度必须为偶数".into());
    }
    (0..clean.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&clean[i..i + 2], 16).map_err(|_| "非法 HEX 字符".to_string()))
        .collect()
}

fn bytes_to_hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02X}")).collect()
}

#[tauri::command]
pub async fn com_list() -> Result<Vec<ComPortInfo>, String> {
    list_ports()
}

#[tauri::command]
pub async fn com_open(port: String, baud_rate: u32, parity: u8, stop_bits: u8, state: tauri::State<'_, Arc<ComState>>) -> Result<(), String> {
    open_port(&state, &port, baud_rate, parity, stop_bits)
}

#[tauri::command]
pub async fn com_close(port: String, state: tauri::State<'_, Arc<ComState>>) -> Result<(), String> {
    close_port(&state, &port);
    Ok(())
}

#[tauri::command]
pub async fn com_write(port: String, data_hex: String, state: tauri::State<'_, Arc<ComState>>) -> Result<u32, String> {
    let bytes = hex_to_bytes(&data_hex)?;
    write_port(&state, &port, &bytes)?;
    Ok(bytes.len() as u32)
}

#[tauri::command]
pub async fn com_read(port: String, max_bytes: u32, state: tauri::State<'_, Arc<ComState>>) -> Result<String, String> {
    Ok(bytes_to_hex(&read_port(&state, &port, max_bytes as usize)?))
}

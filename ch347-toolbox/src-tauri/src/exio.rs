//! STM32 扩展桥（EXIO）：经 CH347 I2C 访问板载 STM32F030（固件 8 字节帧协议）
//! 协议：写 [cmd, a1..a7] 共 8 字节，重复起始读回 8 字节 [status, ...]
//! core_* 为同步核心（Tauri 命令与 MCP 工具共用）
use crate::ch347;
use crate::commands::{i2c_transfer_raw, with_api};
use serde::{Deserialize, Serialize};

pub const DEFAULT_ADDR: u8 = 0x6F;

mod cmd {
    pub const ONLINE: u8 = 0x02;
    pub const CHX_CFG: u8 = 0x03;
    pub const IO_CFG: u8 = 0x11;
    pub const IO_SET: u8 = 0x12;
    pub const IO_GET: u8 = 0x14;
    pub const PWM_CFG: u8 = 0x21;
    pub const PWM_EN: u8 = 0x22;
    pub const ADC_GET: u8 = 0x31;
    pub const RSTO_SET: u8 = 0x41;
    pub const BOOTO_SET: u8 = 0x42;
    pub const OUT_CFG: u8 = 0x43;
    pub const OUT_STATE: u8 = 0x44;
    pub const ADDR_SET: u8 = 0x91;
    pub const CFGMODE_SET: u8 = 0x92;
}

#[derive(Serialize, Clone)]
pub struct ExioInfo {
    pub online: bool,
    pub addr: u8,
    pub cfg_mode: bool,
}

#[derive(Serialize, Clone)]
pub struct ExioIoLevel {
    pub ch: u8,
    pub level: bool,
}

#[derive(Serialize, Clone)]
pub struct ExioAdc {
    pub ch: u8,
    pub raw: u16,
    pub millivolt: u32,
}

static INITED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Reset/Boot Out 的本地配置（目标板属性，持久化于 exio.json "out" 节）
/// 极性 active_low=true 表示低电平有效（低复位 / 低进 Boot）；od=true 表示开漏输出
#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct OutCfg {
    pub rst_od: Option<bool>,
    pub boot_od: Option<bool>,
    pub rst_active_low: Option<bool>,
    pub boot_active_low: Option<bool>,
}

#[derive(Serialize, Clone)]
pub struct ExioOutState {
    /// 输出寄存器（ODR）状态
    pub rst_output: bool,
    pub boot_output: bool,
    /// 线上实际电平（IDR，开漏时反映外部上拉/目标驱动）
    pub rst_level: bool,
    pub boot_level: bool,
    /// 当前驱动类型（固件运行态，复位后回硬件默认）
    pub rst_od: bool,
    pub boot_od: bool,
    /// 本地极性配置（缺省：复位低有效、Boot 高有效）
    pub rst_active_low: bool,
    pub boot_active_low: bool,
}

impl ExioOutState {
    /// 语义状态：线电平是否处于"有效"电平
    pub fn rst_active(&self) -> bool {
        self.rst_level != self.rst_active_low
    }
    pub fn boot_active(&self) -> bool {
        self.boot_level != self.boot_active_low
    }
}

/// 上次 set_addr 的地址与 Out 配置持久化（app_config_dir：Windows %APPDATA%\<bundle>\、Linux ~/.config/<bundle>/ 下的 exio.json），设备重启也不用再手动改
pub(crate) fn config_dir() -> Option<std::path::PathBuf> {
    use tauri::Manager;
    crate::APP_HANDLE.get()?.path().app_config_dir().ok()
}

fn read_json() -> Option<serde_json::Value> {
    let text = std::fs::read_to_string(config_dir()?.join("exio.json")).ok()?;
    serde_json::from_str(&text).ok()
}

fn write_json(v: &serde_json::Value) {
    if let Some(dir) = config_dir() {
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(dir.join("exio.json"), serde_json::to_string_pretty(v).unwrap_or_default());
    }
}

fn saved_addr() -> Option<u8> {
    read_json()?.get("addr")?.as_u64().and_then(|v| u8::try_from(v).ok())
}

fn save_addr(addr: u8) {
    let mut v = read_json().unwrap_or(serde_json::json!({}));
    v["addr"] = serde_json::json!(addr);
    write_json(&v);
}

pub fn saved_out() -> OutCfg {
    read_json()
        .and_then(|v| v.get("out").cloned())
        .and_then(|o| serde_json::from_value(o).ok())
        .unwrap_or_default()
}

fn save_out(cfg: &OutCfg) {
    let mut v = read_json().unwrap_or(serde_json::json!({}));
    if let Ok(o) = serde_json::to_value(cfg) {
        v["out"] = o;
    }
    write_json(&v);
}

/// 工具缺省地址：显式传参 > set_addr 保存的地址 > 0x6F
fn resolve_addr(addr: Option<u8>) -> u8 {
    addr.or_else(saved_addr).unwrap_or(DEFAULT_ADDR)
}

pub fn mark_closed() {
    INITED.store(false, std::sync::atomic::Ordering::Relaxed);
}

/// 每次连接后首次访问时配置 I2C（对齐 Master：400k + 关闭时钟拉伸 + 200ms 硬件异步延时）
unsafe fn ensure_i2c(api: &ch347::Api, index: u32) -> Result<(), String> {
    unsafe {
        if !INITED.load(std::sync::atomic::Ordering::Relaxed) {
            if api.i2c_set(index, 2) == 0 {
                return Err("I2C 速度设置失败".into());
            }
            let _ = api.i2c_set_stretch(index, 0);
            let _ = api.i2c_set_delay_ms(index, 200);
            INITED.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        Ok(())
    }
}

/// 执行一次 8B 命令事务，返回从机响应
pub(crate) unsafe fn transact(api: &ch347::Api, index: u32, addr: u8, frame: [u8; 8]) -> Result<[u8; 8], String> {
    unsafe {
        ensure_i2c(api, index)?;
        let hex = i2c_transfer_raw(api, index, addr, &frame, 8)?;
        let bytes = crate::commands::hex_to_bytes(&hex)?;
        let mut out = [0u8; 8];
        let n = bytes.len().min(8);
        out[..n].copy_from_slice(&bytes[..n]);
        Ok(out)
    }
}

fn frame_with(cmd_byte: u8, args: &[u8]) -> [u8; 8] {
    let mut f = [0u8; 8];
    f[0] = cmd_byte;
    let n = args.len().min(7);
    f[1..1 + n].copy_from_slice(&args[..n]);
    f
}

fn check(resp: [u8; 8], what: &str) -> Result<[u8; 8], String> {
    if resp[0] != 0 {
        return Err(format!("{what} 失败（从机 status={}）", resp[0]));
    }
    Ok(resp)
}

unsafe fn online_raw(api: &ch347::Api, index: u32, addr: u8) -> Result<bool, String> {
    unsafe { Ok(transact(api, index, addr, frame_with(cmd::ONLINE, &[0xAA]))?[1] == 0x55) }
}

/// STM32 重启后 OUT 驱动类型回硬件默认，在线后把本地保存的配置重下发（尽力而为，旧固件忽略）
unsafe fn apply_saved_out_cfg_raw(api: &ch347::Api, index: u32, addr: u8) {
    unsafe {
        let cfg = saved_out();
        let mut mask = 0u8;
        let mut bits = 0u8;
        if let Some(od) = cfg.rst_od {
            mask |= 0x01;
            bits |= u8::from(od);
        }
        if let Some(od) = cfg.boot_od {
            mask |= 0x02;
            bits |= u8::from(od) << 1;
        }
        if mask != 0 {
            let _ = transact(api, index, addr, frame_with(cmd::OUT_CFG, &[mask, bits]));
        }
    }
}

unsafe fn set_cfg_mode_raw(api: &ch347::Api, index: u32, addr: u8, on: bool) -> Result<bool, String> {
    // 固件协议：数据 0xAA 进配置模式 / 0xBB 退出，回显按位取反（0x55 / 0x44）
    let (req, ack) = if on { (0xAAu8, 0x55u8) } else { (0xBBu8, 0x44u8) };
    unsafe { Ok(transact(api, index, addr, frame_with(cmd::CFGMODE_SET, &[req]))?[1] == ack) }
}

fn gate(index: u32) -> Result<(), String> {
    ch347::is_opened(index).then_some(()).ok_or_else(|| "设备未连接".to_string())
}

// ---------- 同步核心（Tauri / MCP 共用，含 USB 卡死自动重连重试） ----------

pub fn exio_online_core(index: u32, addr: Option<u8>) -> Result<ExioInfo, String> {
    gate(index)?;
    let addr = resolve_addr(addr);
    crate::commands::with_hw_retry(index, move || exio_online_once(index, addr))
}

fn exio_online_once(index: u32, addr: u8) -> Result<ExioInfo, String> {
    with_api(|api| unsafe {
        // 仅探测在线，不发 CFGMODE_SET（固件无状态读取命令，那会把板子带进配置模式）
        let online = online_raw(api, index, addr)?;
        if online {
            apply_saved_out_cfg_raw(api, index, addr);
        }
        Ok(ExioInfo { online, addr, cfg_mode: false })
    })
}

pub fn exio_set_mode_core(index: u32, ch: u8, mode: u8, addr: Option<u8>) -> Result<(), String> {
    gate(index)?;
    if ch > 7 || mode > 3 {
        return Err("通道 0-7，模式 0-3（1=IO 2=PWM 3=ADC）".into());
    }
    let addr = resolve_addr(addr);
    crate::commands::with_hw_retry(index, move || {
        with_api(|api| unsafe {
            check(transact(api, index, addr, frame_with(cmd::CHX_CFG, &[ch, mode]))?, "通道模式设置")?;
            Ok(())
        })
    })
}

pub fn exio_io_config_core(index: u32, ch: u8, inout: u8, pull: u8, addr: Option<u8>) -> Result<(), String> {
    gate(index)?;
    if ch > 7 {
        return Err("通道 0-7".into());
    }
    let addr = resolve_addr(addr);
    crate::commands::with_hw_retry(index, move || {
        with_api(|api| unsafe {
            check(transact(api, index, addr, frame_with(cmd::IO_CFG, &[ch, inout, pull]))?, "IO 方向配置")?;
            Ok(())
        })
    })
}

pub fn exio_io_write_core(index: u32, ch: u8, out: bool, addr: Option<u8>) -> Result<(), String> {
    gate(index)?;
    if ch > 7 {
        return Err("通道 0-7".into());
    }
    let addr = resolve_addr(addr);
    crate::commands::with_hw_retry(index, move || {
        with_api(|api| unsafe {
            check(transact(api, index, addr, frame_with(cmd::IO_SET, &[ch, u8::from(out)]))?, "IO 输出")?;
            Ok(())
        })
    })
}

pub fn exio_io_read_core(index: u32, ch: u8, addr: Option<u8>) -> Result<ExioIoLevel, String> {
    gate(index)?;
    if ch > 7 {
        return Err("通道 0-7".into());
    }
    let addr = resolve_addr(addr);
    crate::commands::with_hw_retry(index, move || {
        with_api(|api| unsafe {
            let resp = check(transact(api, index, addr, frame_with(cmd::IO_GET, &[ch]))?, "IO 读取")?;
            Ok(ExioIoLevel { ch, level: resp[2] != 0 })
        })
    })
}

pub fn exio_pwm_set_core(index: u32, ch: u8, freq: u32, duty: u8, enable: bool, addr: Option<u8>) -> Result<(), String> {
    gate(index)?;
    if ch > 3 {
        return Err("PWM 仅通道 0-3".into());
    }
    let addr = resolve_addr(addr);
    crate::commands::with_hw_retry(index, move || {
        with_api(|api| unsafe {
            let mut f = frame_with(cmd::PWM_CFG, &[]);
            f[1] = ch;
            f[2..6].copy_from_slice(&freq.to_le_bytes());
            f[6] = duty;
            check(transact(api, index, addr, f)?, "PWM 参数")?;
            check(transact(api, index, addr, frame_with(cmd::PWM_EN, &[ch, u8::from(enable)]))?, "PWM 开关")?;
            Ok(())
        })
    })
}

pub fn exio_adc_get_core(index: u32, ch: u8, addr: Option<u8>) -> Result<ExioAdc, String> {
    gate(index)?;
    if ch > 3 {
        return Err("ADC 仅通道 0-3".into());
    }
    let addr = resolve_addr(addr);
    crate::commands::with_hw_retry(index, move || {
        with_api(|api| unsafe {
            let resp = check(transact(api, index, addr, frame_with(cmd::ADC_GET, &[ch]))?, "ADC 读取")?;
            let raw = u16::from_le_bytes([resp[2], resp[3]]);
            Ok(ExioAdc { ch, raw, millivolt: raw as u32 * 3300 / 4096 })
        })
    })
}

pub fn exio_out_set_core(index: u32, rst: Option<bool>, boot: Option<bool>, addr: Option<u8>) -> Result<(), String> {
    gate(index)?;
    let addr = resolve_addr(addr);
    crate::commands::with_hw_retry(index, move || {
        with_api(|api| unsafe {
            if let Some(v) = rst {
                check(transact(api, index, addr, frame_with(cmd::RSTO_SET, &[u8::from(v)]))?, "Reset Out")?;
            }
            if let Some(v) = boot {
                check(transact(api, index, addr, frame_with(cmd::BOOTO_SET, &[u8::from(v)]))?, "Boot Out")?;
            }
            Ok(())
        })
    })
}

/// 配置 Out 驱动类型（推挽/开漏，下发固件）与极性（目标板属性，仅存本地）
pub fn exio_out_config_core(
    index: u32,
    rst_od: Option<bool>,
    boot_od: Option<bool>,
    rst_active_low: Option<bool>,
    boot_active_low: Option<bool>,
    addr: Option<u8>,
) -> Result<(), String> {
    gate(index)?;
    let addr = resolve_addr(addr);
    let mut cfg = saved_out();
    if rst_od.is_some() {
        cfg.rst_od = rst_od;
    }
    if boot_od.is_some() {
        cfg.boot_od = boot_od;
    }
    if rst_active_low.is_some() {
        cfg.rst_active_low = rst_active_low;
    }
    if boot_active_low.is_some() {
        cfg.boot_active_low = boot_active_low;
    }
    let mut mask = 0u8;
    let mut bits = 0u8;
    if let Some(od) = cfg.rst_od {
        mask |= 0x01;
        bits |= u8::from(od);
    }
    if let Some(od) = cfg.boot_od {
        mask |= 0x02;
        bits |= u8::from(od) << 1;
    }
    crate::commands::with_hw_retry(index, move || {
        with_api(|api| unsafe {
            if mask != 0 {
                check(transact(api, index, addr, frame_with(cmd::OUT_CFG, &[mask, bits]))?, "Out 驱动配置")?;
            }
            save_out(&cfg);
            Ok(())
        })
    })
}

/// 读取 Out 真实状态（ODR/IDR/驱动类型），合并本地极性给出语义有效状态
pub fn exio_out_get_core(index: u32, addr: Option<u8>) -> Result<ExioOutState, String> {
    gate(index)?;
    let addr = resolve_addr(addr);
    let cfg = saved_out();
    crate::commands::with_hw_retry(index, move || {
        with_api(|api| unsafe {
            let resp = check(transact(api, index, addr, frame_with(cmd::OUT_STATE, &[]))?, "Out 状态读取")?;
            let st = resp[1];
            Ok(ExioOutState {
                rst_output: st & 0x01 != 0,
                boot_output: st & 0x02 != 0,
                rst_level: st & 0x04 != 0,
                boot_level: st & 0x08 != 0,
                rst_od: st & 0x10 != 0,
                boot_od: st & 0x20 != 0,
                rst_active_low: cfg.rst_active_low.unwrap_or(true),
                boot_active_low: cfg.boot_active_low.unwrap_or(false),
            })
        })
    })
}

/// 语义化复位脉冲：按本地极性输出有效电平 low_ms 后释放回无效电平（不受推挽/开漏影响）
pub fn exio_out_reset_pulse_core(index: u32, low_ms: Option<u64>, addr: Option<u8>) -> Result<(), String> {
    gate(index)?;
    let addr = resolve_addr(addr);
    let active_low = saved_out().rst_active_low.unwrap_or(true);
    let low_ms = low_ms.unwrap_or(100).min(10_000);
    crate::commands::with_hw_retry(index, move || {
        with_api(|api| unsafe {
            let active = !active_low;
            check(transact(api, index, addr, frame_with(cmd::RSTO_SET, &[u8::from(active)]))?, "复位有效电平")?;
            std::thread::sleep(std::time::Duration::from_millis(low_ms));
            check(transact(api, index, addr, frame_with(cmd::RSTO_SET, &[u8::from(active_low)]))?, "复位释放")?;
            Ok(())
        })
    })
}

pub fn exio_device_core(index: u32, action: &str, new_addr: Option<u8>, addr: Option<u8>) -> Result<ExioInfo, String> {
    gate(index)?;
    let addr = resolve_addr(addr);
    if action == "set_addr" {
        let new = new_addr.ok_or("缺少 new_addr")?;
        if !(0x08..=0x77).contains(&new) {
            return Err("地址须在 0x08-0x77".into());
        }
    }
    let action = action.to_string();
    crate::commands::with_hw_retry(index, move || exio_device_once(index, &action, new_addr, addr))
}

fn exio_device_once(index: u32, action: &str, new_addr: Option<u8>, addr: u8) -> Result<ExioInfo, String> {
    // 固件已删除 SLAVE_CMD_RST_MCU：改用 CH347 直控 NRST 复位脉冲
    // 注意：stm32_reset_pulse_core 内部也会 with_api（持互斥锁），必须在 exio 的 with_api 之外调用，嵌套会死锁
    if action == "reset" {
        crate::board::stm32_reset_pulse_core(index, None)?;
        return with_api(|api| unsafe {
            // （stm32_reset_pulse_core 已含复位后 500ms 等待，规避 I2C 半启动访问导致驱动崩溃）
            let online = online_raw(api, index, addr)?;
            if online {
                apply_saved_out_cfg_raw(api, index, addr);
            }
            Ok(ExioInfo { online, addr, cfg_mode: false })
        });
    }
    with_api(|api| unsafe {
        match action {
            "cfgmode" => {
                let cfg_mode = set_cfg_mode_raw(api, index, addr, true)?;
                Ok(ExioInfo { online: true, addr, cfg_mode })
            }
            "exit_cfgmode" => {
                let exited = set_cfg_mode_raw(api, index, addr, false)?;
                if !exited {
                    return Err("退出配置模式失败（固件未回显确认，请确认已烧录新固件）".into());
                }
                Ok(ExioInfo { online: true, addr, cfg_mode: false })
            }
            "set_addr" => {
                let new = new_addr.ok_or("缺少 new_addr")?;
                set_cfg_mode_raw(api, index, addr, true)?;
                // 固件收到 ADDR_SET 即写 Flash 并 SystemReset：复位会截断本次事务的读回阶段，
                // 传输层报错属预期，不能作为失败依据——下面用新旧地址探测结果判定
                let _ = transact(api, index, addr, frame_with(cmd::ADDR_SET, &[new]));
                std::thread::sleep(std::time::Duration::from_millis(500));
                if online_raw(api, index, new).unwrap_or(false) {
                    save_addr(new);
                    apply_saved_out_cfg_raw(api, index, new);
                    Ok(ExioInfo { online: true, addr: new, cfg_mode: false })
                } else if online_raw(api, index, addr).unwrap_or(false) {
                    Err("地址设置未生效（旧地址仍应答）".into())
                } else {
                    Err("地址设置后新旧地址均无应答".into())
                }
            }
            other => Err(format!("未知操作 {other}")),
        }
    })
}

// ---------- Tauri 命令 ----------

#[tauri::command]
pub async fn exio_online(index: u32, addr: Option<u8>) -> Result<ExioInfo, String> {
    exio_online_core(index, addr)
}

#[tauri::command]
pub async fn exio_set_mode(index: u32, ch: u8, mode: u8, addr: Option<u8>) -> Result<(), String> {
    exio_set_mode_core(index, ch, mode, addr)
}

#[tauri::command]
pub async fn exio_io_config(index: u32, ch: u8, inout: u8, pull: u8, addr: Option<u8>) -> Result<(), String> {
    exio_io_config_core(index, ch, inout, pull, addr)
}

#[tauri::command]
pub async fn exio_io_write(index: u32, ch: u8, out: bool, addr: Option<u8>) -> Result<(), String> {
    exio_io_write_core(index, ch, out, addr)
}

#[tauri::command]
pub async fn exio_io_read(index: u32, ch: u8, addr: Option<u8>) -> Result<ExioIoLevel, String> {
    exio_io_read_core(index, ch, addr)
}

#[tauri::command]
pub async fn exio_pwm_set(index: u32, ch: u8, freq_hz: u32, duty: u8, enable: bool, addr: Option<u8>) -> Result<(), String> {
    exio_pwm_set_core(index, ch, freq_hz, duty, enable, addr)
}

#[tauri::command]
pub async fn exio_adc_get(index: u32, ch: u8, addr: Option<u8>) -> Result<ExioAdc, String> {
    exio_adc_get_core(index, ch, addr)
}

#[tauri::command]
pub async fn exio_out_set(index: u32, rst: Option<bool>, boot: Option<bool>, addr: Option<u8>) -> Result<(), String> {
    exio_out_set_core(index, rst, boot, addr)
}

#[tauri::command]
pub async fn exio_out_config(
    index: u32,
    rst_od: Option<bool>,
    boot_od: Option<bool>,
    rst_active_low: Option<bool>,
    boot_active_low: Option<bool>,
    addr: Option<u8>,
) -> Result<(), String> {
    exio_out_config_core(index, rst_od, boot_od, rst_active_low, boot_active_low, addr)
}

#[tauri::command]
pub async fn exio_out_get(index: u32, addr: Option<u8>) -> Result<ExioOutState, String> {
    exio_out_get_core(index, addr)
}

#[tauri::command]
pub async fn exio_out_reset_pulse(index: u32, low_ms: Option<u64>, addr: Option<u8>) -> Result<(), String> {
    exio_out_reset_pulse_core(index, low_ms, addr)
}

#[tauri::command]
pub async fn exio_device(index: u32, action: String, new_addr: Option<u8>, addr: Option<u8>) -> Result<ExioInfo, String> {
    exio_device_core(index, &action, new_addr, addr)
}

/// 上次 set_addr 保存的扩展板地址（GUI 初始显示用；None 表示未保存过）
#[tauri::command]
pub async fn exio_saved_addr() -> Option<u8> {
    saved_addr()
}

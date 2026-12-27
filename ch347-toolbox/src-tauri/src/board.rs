//! 板级控制：对外电源（SY6280AAC）、板载 STM32 RESET/BOOT（CH347F GPIO 直控）
//! core_* 为同步核心（Tauri 命令与 MCP 工具共用）
use crate::ch347;
use crate::commands::with_api;
use serde::Serialize;

pub const PIN_LCD_BL: u8 = 0;
pub const PIN_PWR_5V: u8 = 1;
pub const PIN_PWR_3V3: u8 = 2;
pub const PIN_LCD_DC: u8 = 3;
pub const PIN_STM32_RST: u8 = 5;
pub const PIN_STM32_BOOT: u8 = 6;

pub(crate) unsafe fn gpio_write(api: &ch347::Api, index: u32, pin: u8, level: bool) -> Result<(), String> {
    unsafe {
        let mask = 1u8 << pin;
        if api.gpio_set(index, mask, mask, if level { mask } else { 0 }) == 0 {
            return Err(format!("GPIO{pin} 写失败"));
        }
        Ok(())
    }
}

pub(crate) unsafe fn gpio_read(api: &ch347::Api, index: u32) -> Result<(u8, u8), String> {
    unsafe {
        let (mut dir, mut data) = (0u8, 0u8);
        if api.gpio_get(index, &mut dir, &mut data) == 0 {
            return Err("GPIO 读取失败".into());
        }
        Ok((dir, data))
    }
}

/// 引脚切为输出时保留当前电平（否则会瞬间拉低：3.3V/5V 等一路操作会误关另一路）
pub(crate) unsafe fn pin_output(api: &ch347::Api, index: u32, pin: u8) -> Result<(), String> {
    unsafe {
        let mask = 1u8 << pin;
        let (_, data) = gpio_read(api, index)?;
        let keep = if data & mask != 0 { mask } else { 0 };
        if api.gpio_set(index, mask, mask, keep) == 0 {
            return Err(format!("GPIO{pin} 设为输出失败"));
        }
        Ok(())
    }
}

#[derive(Serialize, Clone)]
pub struct BoardStatus {
    pub pwr_3v3: bool,
    pub pwr_5v: bool,
    pub stm32_boot: bool,
    pub stm32_rst: bool,
    pub lcd_bl: bool,
    pub lcd_dc: bool,
}

unsafe fn status_of(api: &ch347::Api, index: u32) -> Result<BoardStatus, String> {
    unsafe {
        let (_, data) = gpio_read(api, index)?;
        let bit = |p: u8| data & (1 << p) != 0;
        Ok(BoardStatus {
            pwr_3v3: bit(PIN_PWR_3V3),
            pwr_5v: bit(PIN_PWR_5V),
            stm32_boot: bit(PIN_STM32_BOOT),
            stm32_rst: bit(PIN_STM32_RST),
            lcd_bl: bit(PIN_LCD_BL),
            lcd_dc: bit(PIN_LCD_DC),
        })
    }
}

fn gate(index: u32) -> Result<(), String> {
    ch347::is_opened(index).then_some(()).ok_or_else(|| "设备未连接".to_string())
}

// ---------- 同步核心（含 USB 卡死自动重连重试） ----------

pub fn board_status_core(index: u32) -> Result<BoardStatus, String> {
    gate(index)?;
    crate::commands::with_hw_retry(index, || board_status_once(index))
}

fn board_status_once(index: u32) -> Result<BoardStatus, String> {
    with_api(|api| unsafe { status_of(api, index) })
}

pub fn power_set_core(index: u32, rail_3v3: Option<bool>, rail_5v: Option<bool>) -> Result<BoardStatus, String> {
    gate(index)?;
    crate::commands::with_hw_retry(index, || power_set_once(index, rail_3v3, rail_5v))
}

fn power_set_once(index: u32, rail_3v3: Option<bool>, rail_5v: Option<bool>) -> Result<BoardStatus, String> {
    with_api(|api| unsafe {
        pin_output(api, index, PIN_PWR_3V3)?;
        pin_output(api, index, PIN_PWR_5V)?;
        if let Some(v) = rail_3v3 {
            gpio_write(api, index, PIN_PWR_3V3, v)?;
        }
        if let Some(v) = rail_5v {
            gpio_write(api, index, PIN_PWR_5V, v)?;
        }
        status_of(api, index)
    })
}

// ---------- 原子引脚操作（组合动作的基本块，全部经由这两个函数操作 BOOT/NRST） ----------

/// 设置 BOOT0 引脚电平（含输出方向切换）
pub(crate) unsafe fn boot_pin_set(api: &ch347::Api, index: u32, level: bool) -> Result<(), String> {
    unsafe {
        pin_output(api, index, PIN_STM32_BOOT)?;
        gpio_write(api, index, PIN_STM32_BOOT, level)
    }
}

/// NRST 低脉冲（active-low），仅操作引脚，不含任何等待
pub(crate) unsafe fn rst_pin_pulse(api: &ch347::Api, index: u32, low_ms: u64) -> Result<(), String> {
    unsafe {
        pin_output(api, index, PIN_STM32_RST)?;
        gpio_write(api, index, PIN_STM32_RST, false)?;
        std::thread::sleep(std::time::Duration::from_millis(low_ms.min(2000)));
        gpio_write(api, index, PIN_STM32_RST, true)
    }
}

fn wait_i2c_slave_boot() {
    // 等扩展 STM32 完成重启：从机 I2C 半启动状态下立即访问总线会触发 WCH 驱动原生崩溃
    std::thread::sleep(std::time::Duration::from_millis(500));
}

// ---------- 组合操作（唯一实现：UI 按钮 / MCP 工具 / 一键烧录共用） ----------

/// 进入板载 STM32 bootloader：BOOT 拉高 + 复位脉冲
pub fn enter_bootloader_core(index: u32) -> Result<(), String> {
    gate(index)?;
    crate::commands::with_hw_retry(index, || {
        with_api(|api| unsafe {
            boot_pin_set(api, index, true)?;
            rst_pin_pulse(api, index, 50)
        })
    })
}

/// 恢复正常运行：BOOT 拉低 + 复位脉冲（含 I2C 从机启动等待）
pub fn run_firmware_core(index: u32) -> Result<(), String> {
    gate(index)?;
    crate::commands::with_hw_retry(index, || {
        with_api(|api| unsafe {
            boot_pin_set(api, index, false)?;
            rst_pin_pulse(api, index, 50)?;
            wait_i2c_slave_boot();
            Ok(())
        })
    })
}

pub fn stm32_boot_set_core(index: u32, level: bool) -> Result<(), String> {
    gate(index)?;
    crate::commands::with_hw_retry(index, || stm32_boot_set_once(index, level))
}

fn stm32_boot_set_once(index: u32, level: bool) -> Result<(), String> {
    with_api(|api| unsafe { boot_pin_set(api, index, level) })
}

/// NRST 低脉冲复位板载 STM32（active-low，含 I2C 从机启动等待）
pub fn stm32_reset_pulse_core(index: u32, low_ms: Option<u64>) -> Result<(), String> {
    gate(index)?;
    crate::commands::with_hw_retry(index, || stm32_reset_pulse_once(index, low_ms))
}

fn stm32_reset_pulse_once(index: u32, low_ms: Option<u64>) -> Result<(), String> {
    with_api(|api| unsafe {
        rst_pin_pulse(api, index, low_ms.unwrap_or(50))?;
        wait_i2c_slave_boot();
        Ok(())
    })
}

/// 板载 STM32F030 一键烧录：
/// enter_bootloader（与首页按钮同一函数，SWD 模拟开关复位后默认路由回板载）→ 释放 USB →
/// OpenOCD halt_only 烧写校验 → 回连 → run_firmware（BOOT 拉低+复位运行）
pub fn stm32_flash_onboard_core(
    index: u32,
    firmware: &str,
    verify: Option<bool>,
    speed_khz: Option<u32>,
) -> Result<crate::swd::SwdResult, String> {
    gate(index)?;
    let fw = std::path::PathBuf::from(firmware.trim());
    if !fw.is_file() {
        return Err(format!("固件文件不存在: {}", fw.display()));
    }

    // 烧录前显示"AI 接管中·正在烧录"状态页（设备仍处于打开态，须在 close 前完成；失败静默）
    crate::lcd::show_asset_best_effort(index, crate::lcd::ASSET_BUSY_FLASH);

    enter_bootloader_core(index)?;

    with_api(|api| unsafe { api.close_device(index); Ok::<(), String>(()) })?;
    ch347::mark_closed(index);
    crate::exio::mark_closed();
    crate::lcd::mark_closed();
    std::thread::sleep(std::time::Duration::from_millis(100));

    // halt_only 路线不依赖适配器 SRST；F030 上 program 的 reset halt 必超时，
    // 复位动作全部由上位机经 rst_pin_pulse 完成
    let result = crate::swd::flash(crate::swd::FlashParams {
        target: "stm32f0x".into(),
        firmware: fw.to_string_lossy().into_owned(),
        verify: verify.unwrap_or(true),
        reset: false,
        speed_khz,
        transport: Some("swd".into()),
        reset_mode: Some("none".into()),
        halt_only: true,
        timeout_secs: 180,
    })?;

    // 收尾：回连设备（openocd 退出后 USB 接口释放需要时间，重试）→ 恢复运行（尽力而为，失败不影响烧录结果）
    let _ = with_api(|api| unsafe {
        for _ in 0..5 {
            if api.open_device(index) {
                return Ok::<(), String>(());
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        Err("重新打开设备失败（请手动重连）".to_string())
    });
    with_api(|api| unsafe { crate::commands::query_info(api, index) })
        .map(|_| ch347::mark_opened(index))
        .ok();
    let _ = run_firmware_core(index);
    // 恢复运行后回到接线引导页（设备已回连；失败静默）
    crate::lcd::show_asset_best_effort(index, crate::lcd::ASSET_CONNECT);
    Ok(result)
}

// ---------- Tauri 命令 ----------

#[tauri::command]
pub async fn board_status(index: u32) -> Result<BoardStatus, String> {
    board_status_core(index)
}

#[tauri::command]
pub async fn power_set(index: u32, rail_3v3: Option<bool>, rail_5v: Option<bool>) -> Result<BoardStatus, String> {
    power_set_core(index, rail_3v3, rail_5v)
}

#[tauri::command]
pub async fn stm32_boot_set(index: u32, level: bool) -> Result<(), String> {
    stm32_boot_set_core(index, level)
}

#[tauri::command]
pub async fn stm32_reset_pulse(index: u32, low_ms: Option<u64>) -> Result<(), String> {
    stm32_reset_pulse_core(index, low_ms)
}

#[tauri::command]
pub async fn stm32_enter_bootloader(index: u32) -> Result<(), String> {
    enter_bootloader_core(index)
}

#[tauri::command]
pub async fn stm32_run_firmware(index: u32) -> Result<(), String> {
    run_firmware_core(index)
}

#[tauri::command]
pub async fn stm32_flash_onboard(
    index: u32,
    firmware: String,
    verify: Option<bool>,
    speed_khz: Option<u32>,
) -> Result<crate::swd::SwdResult, String> {
    stm32_flash_onboard_core(index, &firmware, verify, speed_khz)
}

//! 薄命令层：仅做 FFI 桥接与状态互斥，业务逻辑在前端 TS
use crate::ch347::{self, Api, DeviceInfo, SpiCfgS, ULONG, WINBOOL};
use serde::Serialize;

fn ensure_opened(index: u32) -> Result<(), String> {
    if ch347::is_opened(index) {
        Ok(())
    } else {
        Err(format!("设备 {index} 未连接（I2C/SPI/GPIO 需先连接设备，避免 DLL 对无效句柄崩溃）"))
    }
}

pub(crate) fn with_api<T>(f: impl FnOnce(&Api) -> Result<T, String>) -> Result<T, String> {
    let guard = ch347::api()?;
    let inner = guard.as_ref().map_err(|e| format!("CH347 DLL 加载失败: {e}"))?;
    f(inner)
}

/// WCH 驱动在长驻进程中偶发 USB 传输卡死（重开设备即愈）：
/// 识别底层传输失败特征后自动重开设备并重试一次；NACK/从机状态等协议错误不触发
pub(crate) fn with_hw_retry<T>(index: u32, mut f: impl FnMut() -> Result<T, String>) -> Result<T, String> {
    match f() {
        Ok(v) => Ok(v),
        Err(e) => {
            let wedge = (e.contains("SPI") || e.contains("GPIO") || e.contains("I2C 速度") || e.contains("I2C 传输"))
                && !e.contains("无应答");
            if !wedge || !ch347::is_opened(index) {
                return Err(e);
            }
            ch347::recover(index)?;
            f().map_err(|e2| format!("{e}（已自动重连设备并重试，仍失败: {e2}）"))
        }
    }
}

pub(crate) fn ok(res: WINBOOL, what: &str) -> Result<(), String> {
    if res != 0 { Ok(()) } else { Err(format!("{what} 失败")) }
}

pub(crate) fn hex_to_bytes(hex: &str) -> Result<Vec<u8>, String> {
    let clean: String = hex.chars().filter(|c| !c.is_whitespace()).collect();
    if clean.len() % 2 != 0 {
        return Err("HEX 长度必须为偶数".into());
    }
    (0..clean.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&clean[i..i + 2], 16).map_err(|_| "非法 HEX 字符".to_string()))
        .collect()
}

pub(crate) fn bytes_to_hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02X}")).collect()
}

pub(crate) unsafe fn query_info(api: &Api, index: ULONG) -> Result<DeviceInfo, String> {
    unsafe { api.query_device_info(index) }
}

#[tauri::command]
pub async fn ch347_list_devices() -> Result<Vec<DeviceInfo>, String> {
    with_api(|api| {
        let mut list = Vec::new();
        for index in 0..8u32 {
            unsafe {
                if !api.open_device(index) {
                    continue;
                }
                if let Ok(info) = query_info(api, index) {
                    // 无设备时 DLL 可能返回空序列号条目，过滤掉
                    if !info.serial_number.trim().is_empty() {
                        list.push(info);
                    }
                }
                api.close_device(index);
            }
        }
        Ok(list)
    })
}

#[tauri::command]
pub async fn ch347_open(index: u32) -> Result<DeviceInfo, String> {
    with_api(|api| unsafe {
        if !api.open_device(index) {
            return Err(format!("打开设备 {index} 失败（可能被占用）"));
        }
        match query_info(api, index) {
            Ok(info) => {
                ch347::mark_opened(index);
                apply_i2c_defaults(api, index);
                // 连接成功后尽力显示接线引导页（后台执行，不阻塞；无资源则静默跳过）
                crate::lcd::show_asset_async(index, crate::lcd::ASSET_CONNECT);
                Ok(info)
            }
            Err(e) => {
                api.close_device(index);
                Err(e)
            }
        }
    })
}

#[tauri::command]
pub async fn ch347_close(index: u32) -> Result<(), String> {
    ch347::mark_closed(index);
    crate::exio::mark_closed();
    crate::lcd::mark_closed();
    with_api(|api| unsafe { ok(api.close_device(index), "关闭设备") })
}

#[tauri::command]
pub fn ch347_start_notify() -> Result<(), String> {
    if ch347::notify_armed() {
        return Ok(());
    }
    with_api(|api| unsafe {
        for index in 0..8u32 {
            api.set_device_notify(index, std::ptr::null(), Some(ch347::notify_callback));
        }
        ch347::mark_notify_armed();
        Ok(())
    })
}

// ---------- I2C（帧格式：写缓冲首字节必须是 地址<<1|R/W，由本层拼接） ----------

/// 设备连接后的 I2C 默认配置：遇 NACK 停止（CH347T，尽力而为）
pub(crate) unsafe fn apply_i2c_defaults(api: &Api, index: u32) {
    unsafe {
        let _ = api.i2c_set_ignore_nack(index, 0);
    }
}

/// I2C 传输核心：拼地址字节 + RetACK 检测 NACK（commands 与 MCP 共用）
pub(crate) unsafe fn i2c_transfer_raw(
    api: &Api,
    index: u32,
    dev_addr: u8,
    payload: &[u8],
    read_len: u32,
) -> Result<String, String> {
    unsafe {
        let addr_byte = (dev_addr << 1) | u8::from(read_len > 0);
        let mut frame = Vec::with_capacity(payload.len() + 1);
        frame.push(addr_byte);
        frame.extend_from_slice(payload);
        let mut rbuf = vec![0u8; read_len as usize];
        let rptr = if read_len > 0 { rbuf.as_mut_ptr() as *mut _ } else { std::ptr::null_mut() };
        let mut ack: ULONG = 0;
        if let Some(res) = api.stream_i2c_ret_ack(
            index,
            frame.len() as ULONG,
            frame.as_ptr() as *const _,
            read_len,
            rptr,
            &mut ack,
        ) {
            if res == 0 {
                return Err("I2C 传输失败".into());
            }
            if (ack as usize) < frame.len() {
                return Err(format!("I2C 无应答 (NACK, ACK={ack}/{})", frame.len()));
            }
        } else {
            let res = api.stream_i2c(index, frame.len() as ULONG, frame.as_ptr() as *const _, read_len, rptr);
            if res == 0 {
                return Err("I2C 传输失败".into());
            }
        }
        Ok(bytes_to_hex(&rbuf))
    }
}

/// I2C 地址探测：地址字节写探测，RetACK 版本用 ACK 计数判定
pub(crate) unsafe fn i2c_probe(api: &Api, index: u32, addr: u8) -> bool {
    unsafe {
        let w = [addr << 1];
        let mut ack: ULONG = 0;
        match api.stream_i2c_ret_ack(index, 1, w.as_ptr() as *const _, 0, std::ptr::null_mut(), &mut ack) {
            Some(res) => res != 0 && ack >= 1,
            None => api.stream_i2c(index, 1, w.as_ptr() as *const _, 0, std::ptr::null_mut()) != 0,
        }
    }
}

#[tauri::command]
pub async fn i2c_set_speed(index: u32, mode: u32) -> Result<(), String> {
    ensure_opened(index)?;
    with_hw_retry(index, || with_api(|api| unsafe { ok(api.i2c_set(index, mode), "I2C 速度设置") }))
}

#[tauri::command]
pub async fn i2c_transfer(index: u32, dev_addr: u8, write_hex: String, read_len: u32) -> Result<String, String> {
    ensure_opened(index)?;
    let payload = hex_to_bytes(&write_hex)?;
    with_hw_retry(index, move || with_api(|api| unsafe { i2c_transfer_raw(api, index, dev_addr, &payload, read_len) }))
}

// ---------- SPI ----------

#[derive(serde::Deserialize)]
pub struct SpiConfig {
    pub mode: u8,
    pub clock: u8,
    pub byte_order: u8,
    pub freq_hz: Option<u32>,
}

#[tauri::command]
pub async fn spi_init(index: u32, cfg: SpiConfig) -> Result<(), String> {
    ensure_opened(index)?;
    with_hw_retry(index, || with_api(|api| unsafe {
        if let Some(hz) = cfg.freq_hz {
            api.spi_set_frequency(index, hz);
        }
        let c = SpiCfgS {
            i_mode: cfg.mode,
            i_clock: cfg.clock,
            i_byte_order: cfg.byte_order,
            i_write_read_interval: 0,
            i_out_default_data: 0xFF,
            i_chip_select: 0x80,
            cs1_polarity: 0,
            cs2_polarity: 0,
            is_auto_deactive_cs: 1,
            active_delay: 0,
            delay_deactive: 0,
        };
        ok(api.spi_init(index, &c), "SPI 初始化")
    }))
}

/// SPI 全双工传输（cs：0=CS1 1=CS2，映射为 DLL 片选控制 0x80|bit）
#[tauri::command]
pub async fn spi_transfer(index: u32, cs: u8, write_hex: String, read_len: u32) -> Result<String, String> {
    ensure_opened(index)?;
    let bytes = hex_to_bytes(&write_hex)?;
    let csctl = 0x80 | (cs & 1);
    with_hw_retry(index, move || with_api(|api| unsafe {
        let mut rbuf = vec![0u8; read_len as usize];
        let res = api.spi_write_read(
            index,
            csctl as ULONG,
            bytes.len() as ULONG,
            bytes.as_ptr() as *const _,
            read_len,
            if read_len > 0 { rbuf.as_mut_ptr() as *mut _ } else { std::ptr::null_mut() },
        );
        ok(res, "SPI 传输")?;
        Ok(bytes_to_hex(&rbuf))
    }))
}

// ---------- GPIO ----------

#[derive(Serialize)]
pub struct GpioState {
    pub dir: u8,
    pub data: u8,
}

#[tauri::command]
pub async fn gpio_get(index: u32) -> Result<GpioState, String> {
    ensure_opened(index)?;
    with_hw_retry(index, || with_api(|api| unsafe {
        let (mut dir, mut data) = (0u8, 0u8);
        ok(api.gpio_get(index, &mut dir, &mut data), "GPIO 读取")?;
        Ok(GpioState { dir, data })
    }))
}

#[tauri::command]
pub async fn gpio_set(index: u32, enable: u8, dir_out: u8, data_out: u8) -> Result<(), String> {
    ensure_opened(index)?;
    with_hw_retry(index, || with_api(|api| unsafe { ok(api.gpio_set(index, enable, dir_out, data_out), "GPIO 设置") }))
}

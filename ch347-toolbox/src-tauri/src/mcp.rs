//! 内嵌 MCP 服务器：streamable HTTP（/mcp）+ Bearer 鉴权
//! 端点与鉴权格式对齐 USBToolBox 原版：http://127.0.0.1:4445/mcp，Authorization: Bearer <48hex>
use crate::ch347::{self, SpiCfgS, ULONG};
use crate::commands::{apply_i2c_defaults, bytes_to_hex, hex_to_bytes, i2c_probe, i2c_transfer_raw, ok, query_info, with_api};
use crate::serial::{self, ComState};
use axum::extract::{Request, State};
use axum::http::{header::AUTHORIZATION, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use rmcp::handler::server::router::tool::ToolRouter;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::*;
use rmcp::transport::streamable_http_server::session::local::LocalSessionManager;
use rmcp::transport::streamable_http_server::{StreamableHttpServerConfig, StreamableHttpService};
use rmcp::{schemars, tool, tool_handler, tool_router, ErrorData as McpError, ServerHandler};
use serde::{Deserialize, Serialize};
use tauri::Manager;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

pub const DEFAULT_PORT: u16 = 4445;
const TOKEN_LEN: usize = 48;

// ---------- 工具参数 ----------

#[derive(Deserialize, schemars::JsonSchema)]
struct UartOpenArgs {
    /// Windows COM 口名，如 "COM3"（CH347 串口模式会枚举为 COMx，可用 ch347 相关描述识别）
    port: String,
    /// 波特率，默认 115200
    #[serde(default = "d_115200")]
    baud_rate: u32,
    /// 校验：0=None 1=Odd 2=Even
    #[serde(default)]
    parity: u8,
    /// 停止位：0=1位 2=2位
    #[serde(default)]
    stop_bits: u8,
}
fn d_115200() -> u32 { 115200 }

#[derive(Deserialize, schemars::JsonSchema)]
struct UartPortArgs {
    /// COM 口名
    port: String,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct UartWriteArgs {
    /// COM 口名
    port: String,
    /// 十六进制字节串，如 "55 AA 01" 或 "55AA01"
    data_hex: String,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct UartReadArgs {
    /// COM 口名
    port: String,
    /// 最多读取的字节数
    max_bytes: u32,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct I2cSpeedArgs {
    /// 设备索引
    index: u32,
    /// 速度档：1=100k 2=400k 3=750k 5=200k 6=1M
    mode: u32,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct I2cScanArgs {
    /// 设备索引
    index: u32,
    /// 起始地址（默认 0x08）
    #[serde(default = "d_8")]
    start: u8,
    /// 结束地址（默认 0x77）
    #[serde(default = "d_77")]
    end: u8,
}
fn d_8() -> u8 { 0x08 }
fn d_77() -> u8 { 0x77 }

#[derive(Deserialize, schemars::JsonSchema)]
struct I2cTransferArgs {
    /// 设备索引
    index: u32,
    /// 7 位器件地址（如 0x50）
    dev_addr: u8,
    /// 地址后写入的载荷（寄存器地址等），可为空串
    #[serde(default)]
    write_hex: String,
    /// 写完后读取的字节数
    read_len: u32,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct SpiConfigArgs {
    /// 设备索引
    index: u32,
    /// SPI 模式 0-3
    #[serde(default)]
    mode: u8,
    /// 频率 Hz（如 1000000）
    freq_hz: u32,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct SpiTransferArgs {
    /// 设备索引
    index: u32,
    /// 片选：0=CS1 1=CS2
    #[serde(default)]
    cs: u8,
    /// 写入字节
    #[serde(default)]
    write_hex: String,
    /// 同时读取的字节数
    read_len: u32,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct IndexArgs {
    /// 设备索引
    index: u32,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct GpioSetArgs {
    /// 设备索引
    index: u32,
    /// 操作的引脚掩码（bit0=GPIO0 ... bit7=GPIO7）
    enable_mask: u8,
    /// 方向掩码：对应位 1=输出 0=输入
    dir_out: u8,
    /// 输出电平掩码：对应位 1=高 0=低
    data_out: u8,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct SwdTargetArgs {
    /// 目标芯片配置，如 "stm32f1x"（swd_targets 返回的相对路径或纯名，也接受外部 .cfg 绝对路径）
    target: String,
    /// 适配器速度 kHz（默认用 ch347.cfg 的 10000）
    #[serde(default)]
    speed_khz: Option<u32>,
    /// 传输协议：swd（默认）或 jtag
    #[serde(default)]
    transport: Option<String>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct SwdProgramArgs {
    /// 目标芯片配置，如 "stm32f1x"（swd_targets 返回的相对路径或纯名，也接受外部 .cfg 绝对路径）
    target: String,
    /// 固件文件绝对路径（ELF/HEX/BIN）
    firmware: String,
    /// 烧录后校验（默认 true）
    #[serde(default = "d_true")]
    verify: bool,
    /// 烧录后复位运行（默认 true）
    #[serde(default = "d_true")]
    reset: bool,
    /// 适配器速度 kHz
    #[serde(default)]
    speed_khz: Option<u32>,
    /// 传输协议：swd（默认）或 jtag
    #[serde(default)]
    transport: Option<String>,
    /// 追加 OpenOCD reset_config，如 "none"（NRST 未接适配器 SRST 的目标必须用 none 走 sysresetreq）
    #[serde(default)]
    reset_mode: Option<String>,
    /// 整体超时秒数（默认 180）
    #[serde(default)]
    timeout_secs: Option<u64>,
}
fn d_true() -> bool { true }

#[derive(Deserialize, schemars::JsonSchema)]
struct PowerSetArgs {
    /// 设备索引
    index: u32,
    /// 对外 3.3V 电源（缺省=不改）
    #[serde(default)]
    rail_3v3: Option<bool>,
    /// 对外 5V 电源（缺省=不改）
    #[serde(default)]
    rail_5v: Option<bool>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct BootSetArgs {
    /// 设备索引
    index: u32,
    /// BOOT 电平
    level: bool,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct ResetPulseArgs {
    /// 设备索引
    index: u32,
    /// 复位低电平持续时间 ms（默认 50）
    #[serde(default)]
    low_ms: Option<u64>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct ExioAddrArgs {
    /// 设备索引
    index: u32,
    /// STM32 I2C 地址（默认 0x6F）
    #[serde(default)]
    addr: Option<u8>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct ExioModeArgs {
    /// 设备索引
    index: u32,
    /// 通道 0-3 多功能 / 4-7 普通 IO
    ch: u8,
    /// 模式：1=IO 2=PWM 3=ADC（仅通道 0-3 支持 PWM/ADC）
    mode: u8,
    #[serde(default)]
    addr: Option<u8>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct ExioIoCfgArgs {
    /// 设备索引
    index: u32,
    ch: u8,
    /// 1=输出 0=输入
    inout: u8,
    /// 1=上拉 0=下拉
    pull: u8,
    #[serde(default)]
    addr: Option<u8>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct ExioIoWriteArgs {
    /// 设备索引
    index: u32,
    ch: u8,
    out: bool,
    #[serde(default)]
    addr: Option<u8>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct ExioIoReadArgs {
    /// 设备索引
    index: u32,
    ch: u8,
    #[serde(default)]
    addr: Option<u8>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct ExioPwmArgs {
    /// 设备索引
    index: u32,
    /// 通道 0-3
    ch: u8,
    /// 频率 Hz（10 - 480000）
    freq_hz: u32,
    /// 占空比 0-100
    duty: u8,
    /// 是否启动
    enable: bool,
    #[serde(default)]
    addr: Option<u8>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct ExioAdcArgs {
    /// 设备索引
    index: u32,
    /// 通道 0-3
    ch: u8,
    #[serde(default)]
    addr: Option<u8>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct ExioOutArgs {
    /// 设备索引
    index: u32,
    /// 对外 Reset Out 电平
    #[serde(default)]
    rst: Option<bool>,
    /// 对外 Boot Out 电平
    #[serde(default)]
    boot: Option<bool>,
    #[serde(default)]
    addr: Option<u8>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct ExioDeviceArgs {
    /// 设备索引
    index: u32,
    /// cfgmode=进入配置模式 / exit_cfgmode=退出配置模式 / reset=NRST 复位脉冲 / set_addr=改 I2C 地址（仅前两者与改地址涉及配置模式，IO/PWM/ADC 始终正常模式）
    action: String,
    #[serde(default)]
    new_addr: Option<u8>,
    #[serde(default)]
    addr: Option<u8>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct ExioOutCfgArgs {
    /// 设备索引
    index: u32,
    /// Reset Out 开漏输出（true=开漏 false=推挽；低电平复位目标板建议开漏，避免影响目标 SWD 烧录）
    #[serde(default)]
    rst_od: Option<bool>,
    /// Boot Out 开漏输出（true=开漏 false=推挽）
    #[serde(default)]
    boot_od: Option<bool>,
    /// Reset 低电平有效（true=低有效，缺省 true；目标板为高电平复位时传 false）
    #[serde(default)]
    rst_active_low: Option<bool>,
    /// Boot 低电平有效（true=低有效，缺省 false=高有效）
    #[serde(default)]
    boot_active_low: Option<bool>,
    #[serde(default)]
    addr: Option<u8>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct ExioOutGetArgs {
    /// 设备索引
    index: u32,
    #[serde(default)]
    addr: Option<u8>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct ExioOutPulseArgs {
    /// 设备索引
    index: u32,
    /// 有效电平保持时长 ms（缺省 100）
    #[serde(default)]
    low_ms: Option<u64>,
    #[serde(default)]
    addr: Option<u8>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct LcdFillArgs {
    /// 设备索引
    index: u32,
    /// 颜色 #RRGGBB
    color: String,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct LcdImageArgs {
    /// 设备索引
    index: u32,
    /// 图片绝对路径（png/jpg/bmp，自动缩放整屏）
    path: String,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct LcdShowArgs {
    /// 设备索引
    index: u32,
    /// 状态页资源名：connect / busy_flash / busy_debug / busy_test 或自定义（配置目录 lcd/ 下的 <名>.png）
    name: String,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct LcdPlayGifArgs {
    /// 设备索引
    index: u32,
    /// GIF 文件绝对路径
    path: String,
    /// 循环次数（默认 1，上限 100）
    #[serde(default)]
    loops: Option<u32>,
    /// 最长播放秒数（默认 60，上限 600）
    #[serde(default)]
    max_secs: Option<u64>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct LcdInitArgs {
    /// 设备索引
    index: u32,
    /// SPI 频率 Hz（默认 60MHz）
    #[serde(default)]
    freq_hz: Option<u32>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct OnboardFlashArgs {
    /// 设备索引
    index: u32,
    /// 固件文件绝对路径（ELF/HEX/BIN）
    firmware: String,
    /// 烧录后校验（默认 true）
    #[serde(default = "d_true")]
    verify: bool,
    /// SWD 速度 kHz
    #[serde(default)]
    speed_khz: Option<u32>,
}

// ---------- MCP 工具集 ----------

#[derive(Clone)]
struct Ch347Tools {
    com: Arc<ComState>,
    tool_router: ToolRouter<Ch347Tools>,
}

fn text<T: Serialize>(v: &T) -> Result<CallToolResult, McpError> {
    let s = serde_json::to_string(v)
        .map_err(|e| McpError::internal_error(format!("序列化失败: {e}"), None))?;
    Ok(CallToolResult::success(vec![ContentBlock::text(s)]))
}

fn fail(msg: impl Into<String>) -> Result<CallToolResult, McpError> {
    let mut r = CallToolResult::success(vec![ContentBlock::text(msg.into())]);
    r.is_error = Some(true);
    Ok(r)
}

async fn run<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<Result<T, String>, McpError> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| McpError::internal_error(format!("任务执行失败: {e}"), None))
}

#[tool_router]
impl Ch347Tools {
    fn new(com: Arc<ComState>) -> Self {
        Self { com, tool_router: Self::tool_router() }
    }

    #[tool(description = "列出当前连接的 CH347 设备（index、序列号、芯片型号）")]
    async fn ch347_list_devices(&self) -> Result<CallToolResult, McpError> {
        match run(|| with_api(|api| {
            let mut list = Vec::new();
            for index in 0..8u32 {
                unsafe {
                    if !api.open_device(index) { continue; }
                    if let Ok(info) = query_info(api, index) {
                        if !info.serial_number.trim().is_empty() {
                            list.push(info);
                        }
                    }
                    api.close_device(index);
                }
            }
            Ok(list)
        })).await? {
            Ok(list) => text(&list),
            Err(e) => fail(e),
        }
    }

    #[tool(description = "列出系统可用串口（COM 口，含 CH347 枚举的串口）")]
    async fn com_list(&self) -> Result<CallToolResult, McpError> {
        match run(serial::list_ports).await? {
            Ok(list) => text(&list),
            Err(e) => fail(e),
        }
    }

    #[tool(description = "连接 CH347 设备（I2C/SPI/GPIO 操作前必须先连接）")]
    async fn ch347_open(&self, Parameters(a): Parameters<IndexArgs>) -> Result<CallToolResult, McpError> {
        match run(move || with_api(|api| unsafe {
            if !api.open_device(a.index) {
                return Err(format!("打开设备 {} 失败", a.index));
            }
            match query_info(api, a.index) {
                Ok(info) => {
                    ch347::mark_opened(a.index);
                    apply_i2c_defaults(api, a.index);
                    Ok(info)
                }
                Err(e) => {
                    api.close_device(a.index);
                    Err(e)
                }
            }
        })).await? {
            Ok(info) => text(&info),
            Err(e) => fail(e),
        }
    }

    #[tool(description = "断开 CH347 设备")]
    async fn ch347_close(&self, Parameters(a): Parameters<IndexArgs>) -> Result<CallToolResult, McpError> {
        let index = a.index;
        match run(move || with_api(|api| unsafe {
            ch347::mark_closed(index);
            ok(api.close_device(index), "关闭设备")
        })).await? {
            Ok(()) => text(&serde_json::json!({ "closed": true, "index": index })),
            Err(e) => fail(e),
        }
    }

    #[tool(description = "打开 Windows COM 口并配置波特率/校验/停止位")]
    async fn uart_open(&self, Parameters(a): Parameters<UartOpenArgs>) -> Result<CallToolResult, McpError> {
        let com = self.com.clone();
        let port = a.port.clone();
        match run(move || serial::open_port(&com, &a.port, a.baud_rate, a.parity, a.stop_bits)).await? {
            Ok(()) => text(&serde_json::json!({ "opened": true, "port": port })),
            Err(e) => fail(e),
        }
    }

    #[tool(description = "关闭 COM 口")]
    async fn uart_close(&self, Parameters(a): Parameters<UartPortArgs>) -> Result<CallToolResult, McpError> {
        let com = self.com.clone();
        let port = a.port.clone();
        let port_echo = port.clone();
        match run(move || -> Result<(), String> { serial::close_port(&com, &port); Ok(()) }).await? {
            Ok(()) => text(&serde_json::json!({ "closed": true, "port": port_echo })),
            Err(e) => fail(e),
        }
    }

    #[tool(description = "向 COM 口写入 HEX 字节串")]
    async fn uart_write(&self, Parameters(a): Parameters<UartWriteArgs>) -> Result<CallToolResult, McpError> {
        let com = self.com.clone();
        match run(move || -> Result<usize, String> {
            let bytes = hex_to_bytes(&a.data_hex)?;
            serial::write_port(&com, &a.port, &bytes)?;
            Ok(bytes.len())
        }).await? {
            Ok(n) => text(&serde_json::json!({ "written": n })),
            Err(e) => fail(e),
        }
    }

    #[tool(description = "从 COM 口读取，返回 HEX 字节串（无数据时为空串）")]
    async fn uart_read(&self, Parameters(a): Parameters<UartReadArgs>) -> Result<CallToolResult, McpError> {
        let com = self.com.clone();
        match run(move || -> Result<String, String> {
            Ok(bytes_to_hex(&serial::read_port(&com, &a.port, a.max_bytes as usize)?))
        }).await? {
            Ok(hex) => text(&serde_json::json!({ "data_hex": hex })),
            Err(e) => fail(e),
        }
    }

    #[tool(description = "设置 I2C 总线速度")]
    async fn i2c_set_speed(&self, Parameters(a): Parameters<I2cSpeedArgs>) -> Result<CallToolResult, McpError> {
        match run(move || with_api(|api| unsafe {
            if !ch347::is_opened(a.index) { return Err("设备未连接（先调用 ch347_open）".into()); }
            ok(api.i2c_set(a.index, a.mode), "I2C 速度设置") })).await? {
            Ok(()) => text(&serde_json::json!({ "ok": true })),
            Err(e) => fail(e),
        }
    }

    #[tool(description = "扫描 I2C 总线，返回有应答的 7 位地址列表（地址字节探测 + ACK 计数，空总线返回空列表）")]
    async fn i2c_scan(&self, Parameters(a): Parameters<I2cScanArgs>) -> Result<CallToolResult, McpError> {
        match run(move || with_api(|api| unsafe {
            if !ch347::is_opened(a.index) { return Err("设备未连接（先调用 ch347_open）".into()); }
            let mut found = Vec::new();
            for addr in a.start..=a.end {
                if i2c_probe(api, a.index, addr) {
                    found.push(format!("0x{addr:02X}"));
                }
            }
            Ok(found)
        })).await? {
            Ok(list) => text(&serde_json::json!({ "devices": list })),
            Err(e) => fail(e),
        }
    }

    #[tool(description = "I2C 传输：向 7 位器件地址 dev_addr 写 write_hex 载荷，再读 read_len 字节，返回 HEX（地址字节由服务端拼接，NACK 报错）")]
    async fn i2c_transfer(&self, Parameters(a): Parameters<I2cTransferArgs>) -> Result<CallToolResult, McpError> {
        match run(move || with_api(|api| unsafe {
            if !ch347::is_opened(a.index) { return Err("设备未连接（先调用 ch347_open）".into()); }
            let payload = hex_to_bytes(&a.write_hex)?;
            i2c_transfer_raw(api, a.index, a.dev_addr, &payload, a.read_len)
        })).await? {
            Ok(hex) => text(&serde_json::json!({ "data_hex": hex })),
            Err(e) => fail(e),
        }
    }

    #[tool(description = "配置 SPI（模式 + 频率 Hz），之后可调用 spi_transfer")]
    async fn spi_config(&self, Parameters(a): Parameters<SpiConfigArgs>) -> Result<CallToolResult, McpError> {
        match run(move || with_api(|api| unsafe {
            if !ch347::is_opened(a.index) { return Err("设备未连接（先调用 ch347_open）".into()); }
            api.spi_set_frequency(a.index, a.freq_hz);
            let c = SpiCfgS {
                i_mode: a.mode,
                i_clock: 0,
                i_byte_order: 0,
                i_write_read_interval: 0,
                i_out_default_data: 0xFF,
                i_chip_select: 0x80,
                cs1_polarity: 0,
                cs2_polarity: 0,
                is_auto_deactive_cs: 1,
                active_delay: 0,
                delay_deactive: 0,
            };
            ok(api.spi_init(a.index, &c), "SPI 初始化")
        })).await? {
            Ok(()) => text(&serde_json::json!({ "ok": true })),
            Err(e) => fail(e),
        }
    }

    #[tool(description = "SPI 全双工传输：写 write_hex 同时读 read_len 字节，返回 HEX")]
    async fn spi_transfer(&self, Parameters(a): Parameters<SpiTransferArgs>) -> Result<CallToolResult, McpError> {
        match run(move || with_api(|api| unsafe {
            if !ch347::is_opened(a.index) { return Err("设备未连接（先调用 ch347_open）".into()); }
            let bytes = hex_to_bytes(&a.write_hex)?;
            let mut rbuf = vec![0u8; a.read_len as usize];
            let res = api.spi_write_read(
                a.index,
                a.cs as ULONG,
                bytes.len() as ULONG,
                bytes.as_ptr() as *const _,
                a.read_len,
                if a.read_len > 0 { rbuf.as_mut_ptr() as *mut _ } else { std::ptr::null_mut() },
            );
            ok(res, "SPI 传输")?;
            Ok(bytes_to_hex(&rbuf))
        })).await? {
            Ok(hex) => text(&serde_json::json!({ "data_hex": hex })),
            Err(e) => fail(e),
        }
    }

    #[tool(description = "读取 GPIO 状态，返回 dir/data 掩码（bit0=GPIO0）")]
    async fn gpio_get(&self, Parameters(a): Parameters<IndexArgs>) -> Result<CallToolResult, McpError> {
        let index = a.index;
        match run(move || with_api(|api| unsafe {
            if !ch347::is_opened(index) { return Err("设备未连接（先调用 ch347_open）".into()); }
            let (mut dir, mut data) = (0u8, 0u8);
            ok(api.gpio_get(index, &mut dir, &mut data), "GPIO 读取")?;
            Ok(serde_json::json!({ "dir": dir, "data": data }))
        })).await? {
            Ok(v) => text(&v),
            Err(e) => fail(e),
        }
    }

    #[tool(description = "设置 GPIO：enable_mask 选中的引脚按 dir_out/data_out 生效")]
    async fn gpio_set(&self, Parameters(a): Parameters<GpioSetArgs>) -> Result<CallToolResult, McpError> {
        match run(move || with_api(|api| unsafe {
            if !ch347::is_opened(a.index) { return Err("设备未连接（先调用 ch347_open）".into()); }
            ok(api.gpio_set(a.index, a.enable_mask, a.dir_out, a.data_out), "GPIO 设置")
        })).await? {
            Ok(()) => text(&serde_json::json!({ "ok": true })),
            Err(e) => fail(e),
        }
    }

    #[tool(description = "列出内置 OpenOCD 支持的目标芯片配置（target/*.cfg 相对路径，供 swd_program/swd_detect 的 target 参数使用）")]
    async fn swd_targets(&self) -> Result<CallToolResult, McpError> {
        match run(crate::swd::list_targets).await? {
            Ok(list) => text(&serde_json::json!({ "count": list.len(), "targets": list })),
            Err(e) => fail(e),
        }
    }

    #[tool(description = "SWD/JTAG 连接检测：初始化适配器并列出目标（需模块处于 JTAG/SWD 模式，PID 0x55DD；SPI&IIC 模式会报找不到适配器）")]
    async fn swd_detect(&self, Parameters(a): Parameters<SwdTargetArgs>) -> Result<CallToolResult, McpError> {
        let target = a.target.clone();
        match run(move || crate::swd::detect(&a.target, a.speed_khz, a.transport)).await? {
            Ok(res) => text(&serde_json::json!({
                "success": res.success, "exit_code": res.exit_code,
                "duration_ms": res.duration_ms, "target": target, "log": res.log,
            })),
            Err(e) => fail(e),
        }
    }

    #[tool(description = "SWD/JTAG 烧录固件：调用内置 OpenOCD 执行 program <firmware> verify reset exit，返回完整日志（需 JTAG/SWD 模式 PID 0x55DD）")]
    async fn swd_program(&self, Parameters(a): Parameters<SwdProgramArgs>) -> Result<CallToolResult, McpError> {
        let target = a.target.clone();
        let firmware = a.firmware.clone();
        let timeout = a.timeout_secs.unwrap_or(180);
        let res = run(move || crate::swd::flash(crate::swd::FlashParams {
            target: a.target,
            firmware: a.firmware,
            verify: a.verify,
            reset: a.reset,
            speed_khz: a.speed_khz,
            transport: a.transport,
            reset_mode: a.reset_mode,
            halt_only: false,
            timeout_secs: timeout,
        })).await?;
        match res {
            Ok(res) => text(&serde_json::json!({
                "success": res.success, "exit_code": res.exit_code,
                "duration_ms": res.duration_ms, "target": target, "firmware": firmware, "log": res.log,
            })),
            Err(e) => fail(e),
        }
    }

    // ---------- AIA Debugger 板级功能 ----------

    #[tool(description = "读取板级状态：对外 3.3V/5V 电源、板载 STM32 BOOT/RST、LCD 背光/DC 电平")]
    async fn board_status(&self, Parameters(a): Parameters<IndexArgs>) -> Result<CallToolResult, McpError> {
        match run(move || crate::board::board_status_core(a.index)).await? {
            Ok(s) => text(&s),
            Err(e) => fail(e),
        }
    }

    #[tool(description = "设置对外输出电源（SY6280AAC）：rail_3v3 / rail_5v，缺省项保持不变")]
    async fn power_set(&self, Parameters(a): Parameters<PowerSetArgs>) -> Result<CallToolResult, McpError> {
        match run(move || crate::board::power_set_core(a.index, a.rail_3v3, a.rail_5v)).await? {
            Ok(s) => text(&s),
            Err(e) => fail(e),
        }
    }

    #[tool(description = "设置板载 STM32 BOOT 引脚电平（GPIO6）")]
    async fn stm32_boot_set(&self, Parameters(a): Parameters<BootSetArgs>) -> Result<CallToolResult, McpError> {
        match run(move || crate::board::stm32_boot_set_core(a.index, a.level)).await? {
            Ok(()) => text(&serde_json::json!({ "ok": true })),
            Err(e) => fail(e),
        }
    }

    #[tool(description = "板载 STM32 复位脉冲（NRST 拉低 low_ms 后释放，含 I2C 从机启动等待）")]
    async fn stm32_reset_pulse(&self, Parameters(a): Parameters<ResetPulseArgs>) -> Result<CallToolResult, McpError> {
        match run(move || crate::board::stm32_reset_pulse_core(a.index, a.low_ms)).await? {
            Ok(()) => text(&serde_json::json!({ "ok": true })),
            Err(e) => fail(e),
        }
    }

    #[tool(description = "进入板载 STM32 bootloader（BOOT 拉高+复位脉冲；与一键烧录、界面按钮同一实现）")]
    async fn stm32_enter_bootloader(&self, Parameters(a): Parameters<IndexArgs>) -> Result<CallToolResult, McpError> {
        match run(move || crate::board::enter_bootloader_core(a.index)).await? {
            Ok(()) => text(&serde_json::json!({ "ok": true })),
            Err(e) => fail(e),
        }
    }

    #[tool(description = "退出 bootloader 恢复正常运行（BOOT 拉低+复位脉冲，含 I2C 从机启动等待）")]
    async fn stm32_run_firmware(&self, Parameters(a): Parameters<IndexArgs>) -> Result<CallToolResult, McpError> {
        match run(move || crate::board::run_firmware_core(a.index)).await? {
            Ok(()) => text(&serde_json::json!({ "ok": true })),
            Err(e) => fail(e),
        }
    }

    #[tool(description = "板载 STM32F030 一键烧录：BOOT 拉高→复位→OpenOCD SWD 烧录(stm32f0x)→BOOT 拉低→复位运行，返回完整日志")]
    async fn stm32_flash_onboard(&self, Parameters(a): Parameters<OnboardFlashArgs>) -> Result<CallToolResult, McpError> {
        let firmware = a.firmware.clone();
        match run(move || crate::board::stm32_flash_onboard_core(a.index, &a.firmware, Some(a.verify), a.speed_khz)).await? {
            Ok(res) => text(&serde_json::json!({
                "success": res.success, "exit_code": res.exit_code, "duration_ms": res.duration_ms,
                "target": "stm32f0x", "firmware": firmware, "log": res.log,
            })),
            Err(e) => fail(e),
        }
    }

    #[tool(description = "EXIO 在线检测（板载 STM32 扩展桥），返回 online/cfg_mode")]
    async fn exio_online(&self, Parameters(a): Parameters<ExioAddrArgs>) -> Result<CallToolResult, McpError> {
        match run(move || crate::exio::exio_online_core(a.index, a.addr)).await? {
            Ok(v) => text(&v),
            Err(e) => fail(e),
        }
    }

    #[tool(description = "EXIO 通道模式设置：ch 0-3 多功能（1=IO 2=PWM 3=ADC），ch 4-7 普通 IO（mode=1）")]
    async fn exio_set_mode(&self, Parameters(a): Parameters<ExioModeArgs>) -> Result<CallToolResult, McpError> {
        match run(move || crate::exio::exio_set_mode_core(a.index, a.ch, a.mode, a.addr)).await? {
            Ok(()) => text(&serde_json::json!({ "ok": true })),
            Err(e) => fail(e),
        }
    }

    #[tool(description = "EXIO IO 方向配置：inout 1=输出 0=输入，pull 1=上拉 0=下拉")]
    async fn exio_io_config(&self, Parameters(a): Parameters<ExioIoCfgArgs>) -> Result<CallToolResult, McpError> {
        match run(move || crate::exio::exio_io_config_core(a.index, a.ch, a.inout, a.pull, a.addr)).await? {
            Ok(()) => text(&serde_json::json!({ "ok": true })),
            Err(e) => fail(e),
        }
    }

    #[tool(description = "EXIO IO 输出（通道需先配置为 IO 输出模式）")]
    async fn exio_io_write(&self, Parameters(a): Parameters<ExioIoWriteArgs>) -> Result<CallToolResult, McpError> {
        match run(move || crate::exio::exio_io_write_core(a.index, a.ch, a.out, a.addr)).await? {
            Ok(()) => text(&serde_json::json!({ "ok": true })),
            Err(e) => fail(e),
        }
    }

    #[tool(description = "EXIO IO 读取电平")]
    async fn exio_io_read(&self, Parameters(a): Parameters<ExioIoReadArgs>) -> Result<CallToolResult, McpError> {
        match run(move || crate::exio::exio_io_read_core(a.index, a.ch, a.addr)).await? {
            Ok(v) => text(&v),
            Err(e) => fail(e),
        }
    }

    #[tool(description = "EXIO PWM 设置并启停（ch 0-3，freq 10-480000Hz，duty 0-100%）")]
    async fn exio_pwm_set(&self, Parameters(a): Parameters<ExioPwmArgs>) -> Result<CallToolResult, McpError> {
        match run(move || crate::exio::exio_pwm_set_core(a.index, a.ch, a.freq_hz, a.duty, a.enable, a.addr)).await? {
            Ok(()) => text(&serde_json::json!({ "ok": true })),
            Err(e) => fail(e),
        }
    }

    #[tool(description = "EXIO ADC 读取（ch 0-3，12bit，返回 raw 与毫伏）")]
    async fn exio_adc_get(&self, Parameters(a): Parameters<ExioAdcArgs>) -> Result<CallToolResult, McpError> {
        match run(move || crate::exio::exio_adc_get_core(a.index, a.ch, a.addr)).await? {
            Ok(v) => text(&v),
            Err(e) => fail(e),
        }
    }

    #[tool(description = "EXIO 对外输出控制（原始电平）：rst=Reset Out，boot=Boot Out；语义化操作请用 exio_out_reset_pulse / exio_out_get 结合极性")]
    async fn exio_out_set(&self, Parameters(a): Parameters<ExioOutArgs>) -> Result<CallToolResult, McpError> {
        match run(move || crate::exio::exio_out_set_core(a.index, a.rst, a.boot, a.addr)).await? {
            Ok(()) => text(&serde_json::json!({ "ok": true })),
            Err(e) => fail(e),
        }
    }

    #[tool(description = "EXIO 对外输出配置：rst_od/boot_od 选推挽或开漏（下发固件并持久化），rst_active_low/boot_active_low 设目标板有效极性（仅本机保存）；配置后 exio_online 会自动重应用驱动类型")]
    async fn exio_out_config(&self, Parameters(a): Parameters<ExioOutCfgArgs>) -> Result<CallToolResult, McpError> {
        match run(move || {
            crate::exio::exio_out_config_core(a.index, a.rst_od, a.boot_od, a.rst_active_low, a.boot_active_low, a.addr)
        }).await? {
            Ok(()) => text(&serde_json::json!({ "ok": true })),
            Err(e) => fail(e),
        }
    }

    #[tool(description = "EXIO 对外输出状态读取：输出寄存器、线上实际电平（IDR）、驱动类型，及按极性换算的 rst_active/boot_active 语义状态")]
    async fn exio_out_get(&self, Parameters(a): Parameters<ExioOutGetArgs>) -> Result<CallToolResult, McpError> {
        match run(move || crate::exio::exio_out_get_core(a.index, a.addr)).await? {
            Ok(v) => {
                let mut j = serde_json::to_value(&v).unwrap_or_default();
                if let Some(o) = j.as_object_mut() {
                    o.insert("rst_active".into(), serde_json::json!(v.rst_active()));
                    o.insert("boot_active".into(), serde_json::json!(v.boot_active()));
                }
                text(&j)
            }
            Err(e) => fail(e),
        }
    }

    #[tool(description = "EXIO 语义化复位脉冲：按保存的极性输出有效电平 low_ms 后释放；进目标 bootloader 可先 exio_out_set 置 boot 有效再调本工具")]
    async fn exio_out_reset_pulse(&self, Parameters(a): Parameters<ExioOutPulseArgs>) -> Result<CallToolResult, McpError> {
        match run(move || crate::exio::exio_out_reset_pulse_core(a.index, a.low_ms, a.addr)).await? {
            Ok(()) => text(&serde_json::json!({ "ok": true })),
            Err(e) => fail(e),
        }
    }

    #[tool(description = "EXIO 设备操作：action=cfgmode（进入配置模式，0xAA）/ exit_cfgmode（退出配置模式，0xBB）/ reset（NRST 复位脉冲）/ set_addr（改 I2C 地址，需 new_addr；IO/PWM/ADC 操作无需配置模式）")]
    async fn exio_device(&self, Parameters(a): Parameters<ExioDeviceArgs>) -> Result<CallToolResult, McpError> {
        match run(move || crate::exio::exio_device_core(a.index, &a.action, a.new_addr, a.addr)).await? {
            Ok(v) => text(&v),
            Err(e) => fail(e),
        }
    }

    #[tool(description = "板载 LCD 初始化（1.47寸 ST7789 172×320，SPI 60MHz）")]
    async fn lcd_init(&self, Parameters(a): Parameters<LcdInitArgs>) -> Result<CallToolResult, McpError> {
        match run(move || crate::lcd::lcd_init_core(a.index, a.freq_hz)).await? {
            Ok(()) => text(&serde_json::json!({ "ok": true, "resolution": "172x320" })),
            Err(e) => fail(e),
        }
    }

    #[tool(description = "板载 LCD 纯色填充，color=#RRGGBB")]
    async fn lcd_fill(&self, Parameters(a): Parameters<LcdFillArgs>) -> Result<CallToolResult, McpError> {
        match run(move || crate::lcd::lcd_fill_core(a.index, &a.color)).await? {
            Ok(v) => text(&v),
            Err(e) => fail(e),
        }
    }

    #[tool(description = "板载 LCD 显示图片（png/jpg/bmp，自动缩放整屏显示）")]
    async fn lcd_image(&self, Parameters(a): Parameters<LcdImageArgs>) -> Result<CallToolResult, McpError> {
        match run(move || crate::lcd::lcd_image_core(a.index, &a.path)).await? {
            Ok(v) => text(&v),
            Err(e) => fail(e),
        }
    }

    #[tool(description = "板载 LCD 按资源名显示状态页：connect=接线引导 busy_flash=正在烧录 busy_debug=正在调试 busy_test=闭环测试；也可放自定义 <名>.png 到配置目录 lcd/ 后按名显示（烧录/调试流程会自动切换，手动调用用于 UART 烧录等自管流程）")]
    async fn lcd_show(&self, Parameters(a): Parameters<LcdShowArgs>) -> Result<CallToolResult, McpError> {
        match run(move || crate::lcd::lcd_show_core(a.index, &a.name)).await? {
            Ok(v) => text(&v),
            Err(e) => fail(e),
        }
    }

    #[tool(description = "板载 LCD 播放 GIF 动图（预解码全部帧后逐帧整屏推送，约 20fps；阻塞至播完/中止，返回帧数与耗时）")]
    async fn lcd_play_gif(&self, Parameters(a): Parameters<LcdPlayGifArgs>) -> Result<CallToolResult, McpError> {
        match run(move || crate::lcd::lcd_play_gif_core(a.index, &a.path, a.loops, a.max_secs)).await? {
            Ok(v) => text(&v),
            Err(e) => fail(e),
        }
    }

    #[tool(description = "停止 LCD 动图播放（中止正在进行的 lcd_play_gif）")]
    async fn lcd_stop_play(&self) -> Result<CallToolResult, McpError> {
        crate::lcd::lcd_play_abort();
        text(&serde_json::json!({ "ok": true }))
    }
}

#[tool_handler]
impl ServerHandler for Ch347Tools {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(
            ServerCapabilities::builder()
                .enable_tools()
                .build(),
        )
        .with_server_info(Implementation::new("ch347-toolbox", env!("CARGO_PKG_VERSION")))
    }
}

// ---------- 运行时与 Tauri 命令 ----------

struct Running {
    token: Arc<Mutex<String>>,
    port: u16,
    handle: tauri::async_runtime::JoinHandle<()>,
}

#[derive(Serialize, Clone)]
pub struct McpStatus {
    pub running: bool,
    pub port: u16,
    pub url: String,
    pub token: String,
}

#[derive(Serialize, Deserialize)]
struct McpConfig {
    token: String,
    port: u16,
}

#[derive(Default)]
pub struct McpShared {
    running: Mutex<Option<Running>>,
}

fn config_path(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    let dir = app
        .path()
        .app_config_dir()
        .map_err(|e| format!("无法获取配置目录: {e}"))?;
    Ok(dir.join("mcp.json"))
}

fn new_token() -> String {
    let a = uuid::Uuid::new_v4().simple().to_string();
    let b = uuid::Uuid::new_v4().simple().to_string();
    format!("{a}{b}")[..TOKEN_LEN].to_string()
}

fn env_port() -> u16 {
    std::env::var("CH347_MCP_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(DEFAULT_PORT)
}

fn load_config(app: &tauri::AppHandle) -> Result<McpConfig, String> {
    if let Ok(tok) = std::env::var("CH347_MCP_TOKEN") {
        if tok.len() >= 16 {
            let token = tok[..TOKEN_LEN.min(tok.len())].to_string();
            return Ok(McpConfig { token, port: env_port() });
        }
    }
    let path = config_path(app)?;
    if let Ok(text) = std::fs::read_to_string(&path) {
        if let Ok(cfg) = serde_json::from_str::<McpConfig>(&text) {
            if cfg.token.len() == TOKEN_LEN {
                return Ok(McpConfig { port: env_port(), ..cfg });
            }
        }
    }
    let cfg = McpConfig { token: new_token(), port: env_port() };
    save_config(app, &cfg)?;
    Ok(cfg)
}

fn save_config(app: &tauri::AppHandle, cfg: &McpConfig) -> Result<(), String> {
    let path = config_path(app)?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("创建配置目录失败: {e}"))?;
    }
    let text = serde_json::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    std::fs::write(&path, text).map_err(|e| format!("写入配置失败: {e}"))
}

fn status_of(shared: &McpShared) -> McpStatus {
    let guard = shared.running.lock().unwrap();
    match guard.as_ref() {
        Some(r) => {
            let token = r.token.lock().unwrap().clone();
            McpStatus {
                running: true,
                port: r.port,
                url: format!("http://127.0.0.1:{}/mcp", r.port),
                token,
            }
        }
        None => McpStatus { running: false, port: env_port(), url: String::new(), token: String::new() },
    }
}

async fn auth_mw(State(rt): State<Arc<Mutex<String>>>, req: Request, next: Next) -> Response {
    let expected = format!("Bearer {}", rt.lock().unwrap());
    let valid = req
        .headers()
        .get(AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .map(|v| v.trim() == expected)
        .unwrap_or(false);
    if valid {
        next.run(req).await
    } else {
        StatusCode::UNAUTHORIZED.into_response()
    }
}

pub fn start(app: &tauri::AppHandle, shared: &McpShared) -> Result<McpStatus, String> {
    let mut guard = shared.running.lock().unwrap();
    if guard.is_some() {
        drop(guard);
        return Ok(status_of(shared));
    }
    let cfg = load_config(app)?;
    let token = Arc::new(Mutex::new(cfg.token.clone()));
    let com = app
        .state::<std::sync::Arc<serial::ComState>>()
        .inner()
        .clone();

    let service = StreamableHttpService::new(
        move || Ok(Ch347Tools::new(com.clone())),
        LocalSessionManager::default().into(),
        StreamableHttpServerConfig::default(),
    );
    let router = axum::Router::new()
        .nest_service("/mcp", service)
        .layer(axum::middleware::from_fn_with_state(token.clone(), auth_mw));

    let port = cfg.port;
    let (tx, rx) = std::sync::mpsc::channel::<Result<(), String>>();
    let handle = tauri::async_runtime::spawn(async move {
        match tokio::net::TcpListener::bind(("127.0.0.1", port)).await {
            Ok(listener) => {
                let _ = tx.send(Ok(()));
                let _ = axum::serve(listener, router).await;
            }
            Err(e) => {
                let _ = tx.send(Err(format!("端口 {port} 绑定失败: {e}")));
            }
        }
    });
    let bind_result = rx.recv().map_err(|_| "服务器任务异常退出".to_string())?;
    match bind_result {
        Ok(()) => {
            *guard = Some(Running { token, port, handle });
            drop(guard);
            Ok(status_of(shared))
        }
        Err(e) => Err(e),
    }
}

pub fn stop(shared: &McpShared) -> McpStatus {
    let mut guard = shared.running.lock().unwrap();
    if let Some(r) = guard.take() {
        r.handle.abort();
    }
    drop(guard);
    status_of(shared)
}

pub fn rotate_token(app: &tauri::AppHandle, shared: &McpShared) -> Result<McpStatus, String> {
    let new_tok = new_token();
    let guard = shared.running.lock().unwrap();
    if let Some(r) = guard.as_ref() {
        *r.token.lock().unwrap() = new_tok.clone();
    }
    drop(guard);
    let cfg = McpConfig { token: new_tok, port: env_port() };
    save_config(app, &cfg)?;
    Ok(status_of(shared))
}

// ---------- Tauri 命令 ----------

#[tauri::command]
pub fn mcp_start(app: tauri::AppHandle, state: tauri::State<McpShared>) -> Result<McpStatus, String> {
    start(&app, &state)
}

#[tauri::command]
pub fn mcp_stop(state: tauri::State<McpShared>) -> McpStatus {
    stop(&state)
}

#[tauri::command]
pub fn mcp_status(state: tauri::State<McpShared>) -> McpStatus {
    status_of(&state)
}

#[tauri::command]
pub fn mcp_rotate_token(app: tauri::AppHandle, state: tauri::State<McpShared>) -> Result<McpStatus, String> {
    rotate_token(&app, &state)
}

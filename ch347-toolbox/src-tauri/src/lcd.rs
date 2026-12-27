//! 板载 LCD：1.47" ST7789 172×320，CH347 SPI（60MHz，Mode3）+ GPIO0=背光 / GPIO3=DC（RST 悬空，用软件复位）
//! 像素 RGB565，整帧 16-bit SPI 单次流写（时序与初始化序列对齐 Master 参考实现）
use crate::board::{gpio_write, pin_output, PIN_LCD_BL, PIN_LCD_DC};
use crate::ch347::{self, SpiCfgS};
use crate::commands::{ok, with_api};
use serde::Serialize;
use std::io::BufReader;
use std::sync::atomic::{AtomicBool, Ordering};
use image::{AnimationDecoder, ImageDecoder};

pub const W: u32 = 172;
pub const H: u32 = 320;
const X_OFF: u32 = 34;
const DEFAULT_FREQ_HZ: u32 = 60_000_000;

static INITED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

static PLAY_ABORT: AtomicBool = AtomicBool::new(false);
static PLAYING: AtomicBool = AtomicBool::new(false);

/// 请求中止动图播放（lcd_stop_play 调用；无播放时无副作用）
pub fn lcd_play_abort() {
    PLAY_ABORT.store(true, Ordering::Relaxed);
}

pub fn mark_closed() {
    INITED.store(false, std::sync::atomic::Ordering::Relaxed);
}

pub fn lcd_ready() -> bool {
    INITED.load(std::sync::atomic::Ordering::Relaxed)
}

unsafe fn spi_byte(api: &ch347::Api, index: u32, dc: bool, byte: u8) -> Result<(), String> {
    unsafe {
        gpio_write(api, index, PIN_LCD_DC, dc)?;
        ok(api.spi_write(index, 0x80, 1, 1, &byte as *const u8 as *const _), "SPI 写")?;
        Ok(())
    }
}

unsafe fn wr_reg(api: &ch347::Api, index: u32, reg: u8, data: &[u8]) -> Result<(), String> {
    unsafe {
        spi_byte(api, index, false, reg)?;
        for &d in data {
            spi_byte(api, index, true, d)?;
        }
        Ok(())
    }
}

unsafe fn spi_setup(api: &ch347::Api, index: u32, freq_hz: u32) -> Result<(), String> {
    unsafe {
        api.spi_set_frequency(index, freq_hz);
        ok(api.spi_set_data_bits(index, 0), "SPI 8-bit")?;
        let cfg = SpiCfgS {
            i_mode: 3,
            i_clock: 0,
            i_byte_order: 1,
            i_write_read_interval: 0,
            i_out_default_data: 0xFF,
            i_chip_select: 0x80,
            cs1_polarity: 0,
            cs2_polarity: 0,
            is_auto_deactive_cs: 1,
            active_delay: 0,
            delay_deactive: 0,
        };
        ok(api.spi_init(index, &cfg), "SPI 初始化")
    }
}

/// 设置整屏窗口并进入写 GRAM（X 方向偏移 +34：172 列面板位于 240 列 GRAM 中间）
unsafe fn set_window_full(api: &ch347::Api, index: u32) -> Result<(), String> {
    unsafe {
        let (x0, x1) = (X_OFF, X_OFF + W - 1);
        wr_reg(api, index, 0x2A, &[(x0 >> 8) as u8, (x0 & 0xFF) as u8, (x1 >> 8) as u8, (x1 & 0xFF) as u8])?;
        wr_reg(api, index, 0x2B, &[0, 0, ((H - 1) >> 8) as u8, ((H - 1) & 0xFF) as u8])?;
        spi_byte(api, index, false, 0x2C) // RAMWR
    }
}

/// 整帧写：frame 为 RGB565 像素（H*W，小端字节流）
unsafe fn blit(api: &ch347::Api, index: u32, frame: &[u16]) -> Result<(), String> {
    unsafe {
        set_window_full(api, index)?;
        ok(api.spi_set_data_bits(index, 1), "SPI 16-bit")?;
        gpio_write(api, index, PIN_LCD_DC, true)?;
        let bytes: Vec<u8> = frame.iter().flat_map(|p| p.to_le_bytes()).collect();
        let res = api.spi_write(index, 0x80, bytes.len() as u32, (W * 2) as u32, bytes.as_ptr() as *const _);
        let back8 = api.spi_set_data_bits(index, 0);
        ok(res, "LCD 整帧写入")?;
        ok(back8, "SPI 恢复 8-bit")?;
        Ok(())
    }
}

#[derive(Serialize, Clone)]
pub struct LcdStats {
    pub duration_ms: u128,
}

fn gate(index: u32) -> Result<(), String> {
    ch347::is_opened(index).then_some(()).ok_or_else(|| "设备未连接".to_string())
}

fn gate_idle() -> Result<(), String> {
    (!PLAYING.load(Ordering::Relaxed)).then_some(()).ok_or_else(|| "GIF 播放中，请先停止播放".to_string())
}

// ---------- 同步核心（含 USB 卡死自动重连重试） ----------

/// ST7789 初始化（对齐 Master LCD_Init 序列）
pub fn lcd_init_core(index: u32, freq_hz: Option<u32>) -> Result<(), String> {
    gate(index)?;
    crate::commands::with_hw_retry(index, || lcd_init_once(index, freq_hz))
}

fn lcd_init_once(index: u32, freq_hz: Option<u32>) -> Result<(), String> {
    with_api(|api| unsafe {
        pin_output(api, index, PIN_LCD_BL)?;
        pin_output(api, index, PIN_LCD_DC)?;
        spi_setup(api, index, freq_hz.unwrap_or(DEFAULT_FREQ_HZ))?;
        // RST 引脚悬空：用 SWRESET 软件复位代替硬件复位脉冲
        wr_reg(api, index, 0x01, &[])?; // SWRESET
        std::thread::sleep(std::time::Duration::from_millis(120));

        wr_reg(api, index, 0x36, &[0x00])?;        wr_reg(api, index, 0x3A, &[0x55])?;
        wr_reg(api, index, 0xB2, &[0x0C, 0x0C, 0x00, 0x33, 0x33])?;
        wr_reg(api, index, 0xB7, &[0x35])?;
        wr_reg(api, index, 0xBB, &[0x28])?;
        wr_reg(api, index, 0xC0, &[0x2C])?;
        wr_reg(api, index, 0xC2, &[0x01])?;
        wr_reg(api, index, 0xC3, &[0x0B])?;
        wr_reg(api, index, 0xC4, &[0x20])?;
        wr_reg(api, index, 0xC6, &[0x0F])?;
        wr_reg(api, index, 0xD0, &[0xA4, 0xA1])?;
        wr_reg(api, index, 0xE0, &[0xD0, 0x01, 0x08, 0x0F, 0x11, 0x2A, 0x36, 0x55, 0x44, 0x3A, 0x0B, 0x06, 0x11, 0x20])?;
        wr_reg(api, index, 0xE1, &[0xD0, 0x02, 0x07, 0x0A, 0x0B, 0x18, 0x34, 0x43, 0x4A, 0x2B, 0x1B, 0x1C, 0x22, 0x1F])?;
        wr_reg(api, index, 0x11, &[])?; // SLPOUT
        wr_reg(api, index, 0x21, &[])?; // INVON
        std::thread::sleep(std::time::Duration::from_millis(120));
        wr_reg(api, index, 0x29, &[])?; // DISPON
        wr_reg(api, index, 0x36, &[0x60])?;
        wr_reg(api, index, 0x36, &[0x10])?;
        gpio_write(api, index, PIN_LCD_BL, true)?; // 点亮背光
        INITED.store(true, std::sync::atomic::Ordering::Relaxed);
        Ok(())
    })
}

/// 纯色填充，color 为 #RRGGBB
pub fn lcd_fill_core(index: u32, color: &str) -> Result<LcdStats, String> {
    gate(index)?;
    gate_idle()?;
    let c = u32::from_str_radix(color.trim_start_matches('#'), 16).map_err(|_| "颜色格式 #RRGGBB".to_string())?;
    let rgb565 = ((((c >> 16) & 0xFF) as u16) >> 3) << 11
        | ((((c >> 8) & 0xFF) as u16) >> 2) << 5
        | ((c & 0xFF) as u16 >> 3);
    crate::commands::with_hw_retry(index, move || lcd_fill_once(index, rgb565))
}

fn lcd_fill_once(index: u32, rgb565: u16) -> Result<LcdStats, String> {
    if !lcd_ready() {
        lcd_init_once(index, None)?;
    }
    let start = std::time::Instant::now();
    with_api(|api| unsafe {
        blit(api, index, &vec![rgb565; (W * H) as usize])?;
        Ok(LcdStats { duration_ms: start.elapsed().as_millis() })
    })
}

/// 图片整屏显示（自动缩放到 172×320，RGB565）
pub fn lcd_image_core(index: u32, path: &str) -> Result<LcdStats, String> {
    gate(index)?;
    gate_idle()?;
    let img = image::open(path).map_err(|e| format!("打开图片失败: {e}"))?;
    let img = img.resize_exact(W, H, image::imageops::FilterType::Triangle).to_rgb8();
    let frame: Vec<u16> = img
        .pixels()
        .map(|p| (((p.0[0] as u16) >> 3) << 11) | (((p.0[1] as u16) >> 2) << 5) | ((p.0[2] as u16) >> 3))
        .collect();
    crate::commands::with_hw_retry(index, move || lcd_image_once(index, &frame))
}

fn lcd_image_once(index: u32, frame: &[u16]) -> Result<LcdStats, String> {
    if !lcd_ready() {
        lcd_init_once(index, None)?;
    }
    let start = std::time::Instant::now();
    with_api(|api| unsafe {
        blit(api, index, frame)?;
        Ok(LcdStats { duration_ms: start.elapsed().as_millis() })
    })
}

#[derive(Serialize, Clone)]
pub struct LcdPlayStats {
    pub frames: u32,
    pub loops_done: u32,
    pub duration_ms: u128,
    pub aborted: bool,
}

/// GIF 动图逐帧播放：预解码全部帧（合成+缩放+RGB565），按帧延时整屏推送
/// 播放期间独占 LCD（fill/image 返回错误），可被 lcd_play_abort 中止
pub fn lcd_play_gif_core(index: u32, path: &str, loops: Option<u32>, max_secs: Option<u64>) -> Result<LcdPlayStats, String> {
    gate(index)?;
    if PLAYING.swap(true, Ordering::Relaxed) {
        return Err("已有 GIF 在播放，请先停止".into());
    }
    // 解码前清零中止标志：解码期间到达的 stop 会被首帧检查捕获，不会丢失
    PLAY_ABORT.store(false, Ordering::Relaxed);
    let result = play_gif_inner(index, path, loops.unwrap_or(1).clamp(1, 100), max_secs.unwrap_or(60).clamp(1, 600));
    PLAYING.store(false, Ordering::Relaxed);
    result
}

fn play_gif_inner(index: u32, path: &str, loops: u32, max_secs: u64) -> Result<LcdPlayStats, String> {
    let file = std::fs::File::open(path).map_err(|e| format!("打开 GIF 失败: {e}"))?;
    let decoder = image::codecs::gif::GifDecoder::new(BufReader::new(file))
        .map_err(|e| format!("GIF 解码器创建失败: {e}"))?;
    let (gw, gh) = decoder.dimensions();
    // 预解码：子帧叠加到画布后整体缩放（不处理 Previous/Background 消隐，多数 GIF 为全帧或 Keep）
    let mut canvas = image::RgbaImage::new(gw, gh);
    let mut frames: Vec<(Vec<u16>, u64)> = Vec::new();
    for f in decoder.into_frames() {
        let f = f.map_err(|e| format!("GIF 帧解码失败: {e}"))?;
        let (num, den) = f.delay().numer_denom_ms();
        let delay_ms = num as u64 / den.max(1) as u64;
        let (left, top) = (f.left(), f.top());
        image::imageops::overlay(&mut canvas, &f.into_buffer(), left as i64, top as i64);
        let resized = image::DynamicImage::ImageRgba8(canvas.clone())
            .resize_exact(W, H, image::imageops::FilterType::Triangle)
            .to_rgb8();
        frames.push((
            resized.pixels().map(|p| (((p.0[0] as u16) >> 3) << 11) | (((p.0[1] as u16) >> 2) << 5) | ((p.0[2] as u16) >> 3)).collect(),
            delay_ms.max(20), // LCD 整帧约 40ms，低于 20ms 的延时无意义
        ));
    }
    if frames.is_empty() {
        return Err("GIF 无有效帧".into());
    }

    let start = std::time::Instant::now();
    let deadline = std::time::Duration::from_secs(max_secs);
    let (mut played, mut loops_done, mut aborted) = (0u32, 0u32, false);
    'outer: for _ in 0..loops {
        for (frame, delay_ms) in &frames {
            if PLAY_ABORT.load(Ordering::Relaxed) {
                aborted = true;
                break 'outer;
            }
            if start.elapsed() >= deadline {
                break 'outer;
            }
            let t0 = std::time::Instant::now();
            // 播放中 USB 卡死同样交给 with_hw_retry 自愈（lcd_image_once 会按需重初始化）
            crate::commands::with_hw_retry(index, || lcd_image_once(index, frame))?;
            played += 1;
            let spend = t0.elapsed();
            if spend < std::time::Duration::from_millis(*delay_ms) {
                std::thread::sleep(std::time::Duration::from_millis(*delay_ms) - spend);
            }
        }
        loops_done += 1;
    }
    Ok(LcdPlayStats { frames: played, loops_done, duration_ms: start.elapsed().as_millis(), aborted })
}

// ---------- 状态页资源（AI 接管提示 / 接线引导；按名查找，路径不硬编码，用户可替换） ----------

/// 资源查找目录（优先级序）：配置目录 lcd/（用户可自行替换图片）→ exe 同级 assets/lcd/ → exe 同级
fn asset_dirs() -> Vec<std::path::PathBuf> {
    let mut dirs = Vec::new();
    if let Some(cfg) = crate::exio::config_dir() {
        dirs.push(cfg.join("lcd"));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(d) = exe.parent() {
            dirs.push(d.join("assets").join("lcd"));
            dirs.push(d.to_path_buf());
        }
    }
    dirs
}

/// 约定资源名：connect=接线引导（连接后显示） busy_flash=烧录中 busy_debug=调试中 busy_test=闭环测试中
pub const ASSET_CONNECT: &str = "connect";
pub const ASSET_BUSY_FLASH: &str = "busy_flash";
pub const ASSET_BUSY_DEBUG: &str = "busy_debug";
pub const ASSET_BUSY_TEST: &str = "busy_test";

/// 按资源名显示状态页（任意 <名>.png 放进资源目录即可扩展，名字仅限字母数字与 _ -）
pub fn lcd_show_core(index: u32, name: &str) -> Result<LcdStats, String> {
    gate(index)?;
    gate_idle()?;
    let name = name.trim();
    if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') {
        return Err("资源名仅限字母数字与 _ -".into());
    }
    let path = asset_dirs()
        .iter()
        .map(|d| d.join(format!("{name}.png")))
        .find(|p| p.exists())
        .ok_or_else(|| format!("未找到状态页资源 {name}.png（可将同名 PNG 放入配置目录 lcd/ 下自定义）"))?;
    lcd_image_core(index, &path.to_string_lossy())
}

/// 后台尽力显示（不阻塞、失败静默）：用于连接成功等非关键路径
pub fn show_asset_async(index: u32, name: &'static str) {
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(150));
        let _ = lcd_show_core(index, name);
    });
}

/// 同步尽力显示（失败静默）：用于烧录/调试流程前后，须在占用 USB 前完成
pub fn show_asset_best_effort(index: u32, name: &str) {
    let _ = lcd_show_core(index, name);
}

/// 不带索引的尽力显示（取任一已打开设备）：供 swd 等无 index 入口的流程使用
pub fn show_named_best_effort(name: &str) {
    let index = (0..8).find(|&i| ch347::is_opened(i));
    if let Some(i) = index {
        let _ = lcd_show_core(i, name);
    }
}

// ---------- Tauri 命令 ----------

#[tauri::command]
pub async fn lcd_init(index: u32, freq_hz: Option<u32>) -> Result<(), String> {
    lcd_init_core(index, freq_hz)
}

#[tauri::command]
pub async fn lcd_fill(index: u32, color: String) -> Result<LcdStats, String> {
    lcd_fill_core(index, &color)
}

#[tauri::command]
pub async fn lcd_image(index: u32, path: String) -> Result<LcdStats, String> {
    lcd_image_core(index, &path)
}

#[tauri::command]
pub async fn lcd_play_gif(index: u32, path: String, loops: Option<u32>, max_secs: Option<u64>) -> Result<LcdPlayStats, String> {
    tauri::async_runtime::spawn_blocking(move || lcd_play_gif_core(index, &path, loops, max_secs))
        .await
        .map_err(|e| format!("播放任务异常: {e}"))?
}

#[tauri::command]
pub async fn lcd_show(index: u32, name: String) -> Result<LcdStats, String> {
    lcd_show_core(index, &name)
}

#[tauri::command]
pub async fn lcd_stop_play() -> bool {
    lcd_play_abort();
    true
}

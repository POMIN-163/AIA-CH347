//! SWD/JTAG 烧录：调用内置官方 OpenOCD（CH347 版，resources/openocd）
//! 单次会话式：openocd ... -c "program <fw> verify reset exit"，进程退出后返回全量日志
use serde::Serialize;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[cfg(windows)]
use std::os::windows::process::CommandExt;
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

const DETECT_TIMEOUT_SECS: u64 = 30;

// ---------- OpenOCD 根目录解析 ----------

/// 可执行文件名（Windows 为 openocd.exe，Linux/macOS 为 openocd）
fn openocd_bin() -> &'static str {
    if cfg!(windows) { "openocd.exe" } else { "openocd" }
}

static ROOT: std::sync::OnceLock<Result<PathBuf, String>> = std::sync::OnceLock::new();

fn root_candidates() -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Ok(d) = std::env::var("CH347_OPENOCD_DIR") {
        v.push(PathBuf::from(d));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            v.push(dir.join("openocd"));
            v.push(dir.join("resources").join("openocd"));
        }
    }
    v.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources").join("openocd"));
    v
}

pub fn openocd_root() -> Result<&'static PathBuf, String> {
    ROOT.get_or_init(|| {
        let bin = openocd_bin();
        root_candidates()
            .into_iter()
            .find(|p| p.join("bin").join(bin).exists())
            .ok_or_else(|| {
                format!("未找到 OpenOCD（openocd/bin/{bin}）；可用环境变量 CH347_OPENOCD_DIR 指定（Linux 需自行提供支持 CH347 的 openocd）")
            })
    })
    .as_ref()
    .map_err(|e: &String| e.clone())
}

// ---------- 目标配置列表 ----------

static TARGETS: std::sync::OnceLock<std::sync::Mutex<Option<Vec<String>>>> = std::sync::OnceLock::new();

fn collect_cfg(dir: &Path, base: &Path, out: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    let mut items: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    items.sort();
    for p in items {
        if p.is_dir() {
            collect_cfg(&p, base, out);
        } else if p.extension().and_then(|s| s.to_str()) == Some("cfg") {
            if let Ok(rel) = p.strip_prefix(base) {
                out.push(rel.to_string_lossy().replace('\\', "/"));
            }
        }
    }
}

pub fn list_targets() -> Result<Vec<String>, String> {
    let root = openocd_root()?.clone();
    let cell = TARGETS.get_or_init(|| std::sync::Mutex::new(None));
    if let Ok(g) = cell.lock() {
        if let Some(list) = g.as_ref() {
            return Ok(list.clone());
        }
    }
    let base = root.join("scripts").join("target");
    let mut out = Vec::new();
    collect_cfg(&base, &base, &mut out);
    if let Ok(mut g) = cell.lock() {
        *g = Some(out.clone());
    }
    Ok(out)
}

/// 目标解析：相对 scripts/target 的路径、纯文件名（如 "stm32f1x"），或外部绝对路径
pub fn resolve_target(name: &str) -> Result<PathBuf, String> {
    let root = openocd_root()?.clone();
    let norm = name.trim().replace('\\', "/");
    let with_cfg = if norm.ends_with(".cfg") { norm.clone() } else { format!("{norm}.cfg") };
    let target_dir = root.join("scripts").join("target");
    let direct = target_dir.join(&with_cfg);
    if direct.is_file() {
        return Ok(direct);
    }
    if !with_cfg.contains('/') {
        if let Some(rel) = list_targets()?.iter().find(|t| t.ends_with(&with_cfg)) {
            return Ok(target_dir.join(rel));
        }
    }
    let abs = PathBuf::from(&norm);
    if abs.is_absolute() && abs.is_file() {
        return Ok(abs);
    }
    Err(format!("找不到目标配置 {name}（从 swd_targets 返回的列表中选择）"))
}

// ---------- 进程执行 ----------

#[derive(Serialize, Clone)]
pub struct SwdResult {
    pub success: bool,
    pub exit_code: Option<i32>,
    pub duration_ms: u128,
    pub log: String,
}

fn spawn_openocd(extra_args: &[String], timeout: Duration) -> Result<SwdResult, String> {
    let root = openocd_root()?.clone();
    let exe = root.join("bin").join(openocd_bin());
    if !exe.is_file() {
        return Err(format!("找不到 {}", exe.display()));
    }
    let mut args: Vec<String> = vec![
        "-s".into(), root.join("scripts").to_string_lossy().into_owned(),
        "-c".into(), "tcl port disabled".into(),
        "-c".into(), "gdb port disabled".into(),
        "-c".into(), "telnet port disabled".into(),
        "-f".into(), root.join("bin").join("ch347.cfg").to_string_lossy().into_owned(),
    ];
    args.extend_from_slice(extra_args);

    let mut cmd = Command::new(&exe);
    cmd.args(&args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    let mut child = cmd.spawn().map_err(|e| format!("启动 OpenOCD 失败: {e}"))?;

    let out_pipe = child.stdout.take();
    let err_pipe = child.stderr.take();
    let out_h = std::thread::spawn(move || {
        let mut s = String::new();
        if let Some(mut p) = out_pipe { let _ = p.read_to_string(&mut s); }
        s
    });
    let err_h = std::thread::spawn(move || {
        let mut s = String::new();
        if let Some(mut p) = err_pipe { let _ = p.read_to_string(&mut s); }
        s
    });

    let start = Instant::now();
    let mut timed_out = false;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) => {
                if start.elapsed() >= timeout {
                    timed_out = true;
                    let _ = child.kill();
                    let _ = child.wait();
                    break None;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(e) => return Err(format!("等待 OpenOCD 退出失败: {e}")),
        }
    };
    let log = format!("{}{}", out_h.join().unwrap_or_default(), err_h.join().unwrap_or_default());
    if timed_out {
        return Ok(SwdResult {
            success: false,
            exit_code: None,
            duration_ms: start.elapsed().as_millis(),
            log: format!("{log}\n[超时 {timeout:?}，已强制终止 OpenOCD]"),
        });
    }
    let code = status.and_then(|s| s.code());
    let success = code == Some(0) && !log.lines().any(|l| l.trim_start().starts_with("Error:"));
    Ok(SwdResult { success, exit_code: code, duration_ms: start.elapsed().as_millis(), log })
}

fn quote_path(p: &Path) -> String {
    format!("\"{}\"", p.to_string_lossy().replace('\\', "/"))
}

pub struct FlashParams {
    pub target: String,
    pub firmware: String,
    pub verify: bool,
    pub reset: bool,
    pub speed_khz: Option<u32>,
    pub transport: Option<String>,
    /// 追加 reset_config（如 "none"），在 target cfg 之后注入以覆盖其默认值
    pub reset_mode: Option<String>,
    /// true = 不用 program（其内部 reset halt 在部分目标上必超时），改 init→halt→write_image→verify_image
    pub halt_only: bool,
    pub timeout_secs: u64,
}

pub fn flash(p: FlashParams) -> Result<SwdResult, String> {
    let fw = PathBuf::from(p.firmware.trim());
    if !fw.is_file() {
        return Err(format!("固件文件不存在: {}", fw.display()));
    }
    // 烧录开始：显示"AI 接管中·正在烧录"（在 openocd 占用 USB 前完成；板载一键烧录已在调用方显示过，重复同名页无害）
    crate::lcd::show_named_best_effort(crate::lcd::ASSET_BUSY_FLASH);
    let tgt = resolve_target(&p.target)?;
    // transport select 需在目标 cfg 之前（OpenOCD 惯例：接口 → 传输 → 目标）
    let mut extra: Vec<String> = Vec::new();
    if let Some(t) = p.transport.as_deref().filter(|t| !t.is_empty()) {
        extra.push("-c".into());
        extra.push(format!("transport select {t}"));
    }
    extra.push("-f".into());
    extra.push(tgt.to_string_lossy().into_owned());
    // 必须放在 target cfg 之后：多数 STM32 cfg 自带 reset_config srst_nogate，
    // 会覆盖更早传入的值；适配器 SRST 未接目标 NRST 时需用 none(sysresetreq) 覆盖回来
    if let Some(m) = p.reset_mode.as_deref().filter(|m| !m.is_empty()) {
        extra.push("-c".into());
        extra.push(format!("reset_config {m}"));
    }
    if let Some(khz) = p.speed_khz {
        extra.push("-c".into());
        extra.push(format!("adapter speed {khz}"));
    }
    if p.halt_only {
        // -c 阶段在 init 之前，必须整体分号拼接（与 detect 同法）
        let mut seq = vec!["init".to_string(), "halt".to_string()];
        seq.push(format!("flash write_image erase {}", quote_path(&fw)));
        if p.verify {
            seq.push(format!("verify_image {}", quote_path(&fw)));
        }
        seq.push("shutdown".into());
        extra.push("-c".into());
        extra.push(seq.join("; "));
    } else {
        let mut toks = vec!["program".to_string(), quote_path(&fw)];
        if p.verify { toks.push("verify".into()); }
        if p.reset { toks.push("reset".into()); }
        toks.push("exit".into());
        extra.push("-c".into());
        extra.push(toks.join(" "));
    }
    let res = spawn_openocd(&extra, Duration::from_secs(p.timeout_secs.max(10)))?;
    // 烧录结束后回到接线引导页（尽力而为）
    crate::lcd::show_named_best_effort(crate::lcd::ASSET_CONNECT);
    Ok(res)
}

pub fn detect(target: &str, speed_khz: Option<u32>, transport: Option<String>) -> Result<SwdResult, String> {
    // 调试/探测会话开始：显示"AI 接管中·正在调试"（在 openocd 占用 USB 前完成；失败静默）
    crate::lcd::show_named_best_effort(crate::lcd::ASSET_BUSY_DEBUG);
    let tgt = resolve_target(target)?;
    let mut extra: Vec<String> = Vec::new();
    if let Some(t) = transport.as_deref().filter(|t| !t.is_empty()) {
        extra.push("-c".into());
        extra.push(format!("transport select {t}"));
    }
    extra.push("-f".into());
    extra.push(tgt.to_string_lossy().into_owned());
    if let Some(khz) = speed_khz {
        extra.push("-c".into());
        extra.push(format!("adapter speed {khz}"));
    }
    extra.push("-c".into());
    extra.push("init; targets; shutdown".into());
    let res = spawn_openocd(&extra, Duration::from_secs(DETECT_TIMEOUT_SECS))?;
    crate::lcd::show_named_best_effort(crate::lcd::ASSET_CONNECT);
    Ok(res)
}

// ---------- Tauri 命令 ----------

#[tauri::command]
pub async fn swd_targets() -> Result<Vec<String>, String> {
    list_targets()
}

#[tauri::command]
pub async fn swd_detect(
    target: String,
    speed_khz: Option<u32>,
    transport: Option<String>,
) -> Result<SwdResult, String> {
    tauri::async_runtime::spawn_blocking(move || detect(&target, speed_khz, transport))
        .await
        .map_err(|e| format!("任务执行失败: {e}"))?
}

#[tauri::command]
pub async fn swd_flash(
    target: String,
    firmware: String,
    verify: Option<bool>,
    reset: Option<bool>,
    speed_khz: Option<u32>,
    transport: Option<String>,
    reset_mode: Option<String>,
    timeout_secs: Option<u64>,
) -> Result<SwdResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        flash(FlashParams {
            target,
            firmware,
            verify: verify.unwrap_or(true),
            reset: reset.unwrap_or(true),
            speed_khz,
            transport,
            reset_mode,
            halt_only: false,
            timeout_secs: timeout_secs.unwrap_or(180),
        })
    })
    .await
    .map_err(|e| format!("任务执行失败: {e}"))?
}

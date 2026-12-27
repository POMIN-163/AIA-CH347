mod board;
mod ch347;
mod commands;
mod exio;
mod lcd;
mod mcp;
mod serial;
mod swd;

use std::sync::OnceLock;
use tauri::{AppHandle, Manager};

pub static APP_HANDLE: OnceLock<AppHandle> = OnceLock::new();

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            APP_HANDLE.set(app.handle().clone()).ok();
            // 自测/自动化：CH347_MCP_AUTOSTART=1 时启动即开启 MCP 服务
            if std::env::var("CH347_MCP_AUTOSTART").map(|v| v == "1").unwrap_or(false) {
                let handle = app.handle().clone();
                let shared = app.state::<mcp::McpShared>();
                if let Err(e) = mcp::start(&handle, &shared) {
                    eprintln!("MCP autostart failed: {e}");
                }
            }
            Ok(())
        })
        .manage(std::sync::Arc::new(serial::ComState::new()))
        .manage(mcp::McpShared::default())
        .invoke_handler(tauri::generate_handler![
            commands::ch347_list_devices,
            commands::ch347_open,
            commands::ch347_close,
            commands::ch347_start_notify,
            commands::i2c_set_speed,
            commands::i2c_transfer,
            commands::spi_init,
            commands::spi_transfer,
            commands::gpio_get,
            commands::gpio_set,
            board::board_status,
            board::power_set,
            board::stm32_boot_set,
            board::stm32_reset_pulse,
            board::stm32_enter_bootloader,
            board::stm32_run_firmware,
            board::stm32_flash_onboard,
            exio::exio_online,
            exio::exio_set_mode,
            exio::exio_io_config,
            exio::exio_io_write,
            exio::exio_io_read,
            exio::exio_pwm_set,
            exio::exio_adc_get,
            exio::exio_out_set,
            exio::exio_out_config,
            exio::exio_out_get,
            exio::exio_out_reset_pulse,
            exio::exio_device,
            exio::exio_saved_addr,
            lcd::lcd_init,
            lcd::lcd_fill,
            lcd::lcd_image,
            lcd::lcd_show,
            lcd::lcd_play_gif,
            lcd::lcd_stop_play,
            serial::com_list,
            serial::com_open,
            serial::com_close,
            serial::com_write,
            serial::com_read,
            swd::swd_targets,
            swd::swd_detect,
            swd::swd_flash,
            mcp::mcp_start,
            mcp::mcp_stop,
            mcp::mcp_status,
            mcp::mcp_rotate_token,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

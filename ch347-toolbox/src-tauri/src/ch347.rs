//! CH347 官方库动态加载与 FFI 绑定（统一 Api 方法面）
//! - Windows: CH347DLLA64.dll（签名依据沁恒官方 CH347DLL.H V1.5，index 制）
//! - Linux:   libch347.so（依据官方 CH341PAR_LINUX 包 ch347_lib.h，/dev 路径 + fd 制）
//! 平台差异（句柄类型、fd 表、/dev 枚举、bool 返回宽度）全部封装在本文件，
//! 上层只看到 index 制 + i32 布尔返回的统一方法。
use libloading::Library;
use serde::Serialize;
use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

pub type ULONG = u32;
pub type UCHAR = u8;
pub type USHORT = u16;
pub type HANDLE = *mut c_void;
pub type WINBOOL = i32;

pub const CHIP_TYPE_CH341: u8 = 0;
pub const CHIP_TYPE_CH347T: u8 = 1;
pub const CHIP_TYPE_CH347F: u8 = 2;
pub const CHIP_TYPE_CH339W: u8 = 3;

pub const DEVICE_ARRIVAL: ULONG = 3;
pub const DEVICE_REMOVE: ULONG = 0;

#[repr(C, packed)]
#[derive(Clone, Copy)]
pub struct SpiCfgS {
    pub i_mode: UCHAR,
    pub i_clock: UCHAR,
    pub i_byte_order: UCHAR,
    pub i_write_read_interval: USHORT,
    pub i_out_default_data: UCHAR,
    pub i_chip_select: ULONG,
    pub cs1_polarity: UCHAR,
    pub cs2_polarity: UCHAR,
    pub is_auto_deactive_cs: USHORT,
    pub active_delay: USHORT,
    pub delay_deactive: ULONG,
}

#[derive(Serialize, Clone)]
pub struct DeviceInfo {
    pub index: u32,
    pub serial_number: String,
    pub chip_type: u8,
    pub chip_type_name: String,
    pub usb_class: u8,
    pub func_type: u8,
    pub chip_mode: u8,
    pub if_num: u8,
    pub func_desc: String,
    pub product: String,
}

pub fn chip_type_name(t: u8) -> String {
    match t {
        CHIP_TYPE_CH341 => "CH341",
        CHIP_TYPE_CH347T => "CH347T",
        CHIP_TYPE_CH347F => "CH347F",
        CHIP_TYPE_CH339W => "CH339W",
        _ => "Unknown",
    }
    .to_string()
}

fn cstr(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).to_string()
}

// ============================ Windows 实现 ============================

#[cfg(windows)]
mod imp {
    use super::*;

    #[repr(C, packed)]
    #[derive(Clone, Copy)]
    pub struct DeviceInforS {
        pub i_index: UCHAR,
        pub device_path: [UCHAR; 260],
        pub usb_class: UCHAR,
        pub func_type: UCHAR,
        pub device_id: [u8; 64],
        pub chip_mode: UCHAR,
        pub dev_handle: HANDLE,
        pub bulk_out_endp_max_size: USHORT,
        pub bulk_in_endp_max_size: USHORT,
        pub usb_speed_type: UCHAR,
        pub ch347_if_num: UCHAR,
        pub data_up_endp: UCHAR,
        pub data_dn_endp: UCHAR,
        pub product_string: [u8; 64],
        pub manufacturer_string: [u8; 64],
        pub write_timeout: ULONG,
        pub read_timeout: ULONG,
        pub func_desc_str: [u8; 64],
        pub firmware_ver: UCHAR,
    }

    pub struct Api {
        _lib: Library,
        open_device_raw: unsafe extern "system" fn(ULONG) -> HANDLE,
        close_device_raw: unsafe extern "system" fn(ULONG) -> WINBOOL,
        get_serial_number_raw: unsafe extern "system" fn(ULONG, *mut UCHAR) -> WINBOOL,
        get_device_infor_raw: unsafe extern "system" fn(ULONG, *mut DeviceInforS) -> WINBOOL,
        get_chip_type_raw: unsafe extern "system" fn(ULONG) -> UCHAR,
        set_device_notify_raw:
            unsafe extern "system" fn(ULONG, *const u8, Option<unsafe extern "system" fn(ULONG)>) -> WINBOOL,
        i2c_set_raw: unsafe extern "system" fn(ULONG, ULONG) -> WINBOOL,
        stream_i2c_raw: unsafe extern "system" fn(ULONG, ULONG, *const c_void, ULONG, *mut c_void) -> WINBOOL,
        /// 可选：返回 ACK 数量（用于扫描/NACK 检测），旧版 DLL 可能没有
        stream_i2c_ret_ack_raw:
            Option<unsafe extern "system" fn(ULONG, ULONG, *const c_void, ULONG, *mut c_void, *mut ULONG) -> WINBOOL>,
        /// 可选：CH347T 专用 NACK 行为（0=遇 NACK 停止）
        i2c_set_ignore_nack_raw: Option<unsafe extern "system" fn(ULONG, UCHAR) -> WINBOOL>,
        spi_init_raw: unsafe extern "system" fn(ULONG, *const SpiCfgS) -> WINBOOL,
        spi_set_frequency_raw: unsafe extern "system" fn(ULONG, ULONG) -> WINBOOL,
        spi_set_data_bits_raw: unsafe extern "system" fn(ULONG, UCHAR) -> WINBOOL,
        spi_write_raw: unsafe extern "system" fn(ULONG, ULONG, ULONG, ULONG, *const c_void) -> WINBOOL,
        spi_write_read_raw:
            unsafe extern "system" fn(ULONG, ULONG, ULONG, *const c_void, ULONG, *mut c_void) -> WINBOOL,
        i2c_set_stretch_raw: unsafe extern "system" fn(ULONG, WINBOOL) -> WINBOOL,
        i2c_set_delay_ms_raw: unsafe extern "system" fn(ULONG, ULONG) -> WINBOOL,
        gpio_get_raw: unsafe extern "system" fn(ULONG, *mut UCHAR, *mut UCHAR) -> WINBOOL,
        gpio_set_raw: unsafe extern "system" fn(ULONG, UCHAR, UCHAR, UCHAR) -> WINBOOL,
    }

    pub(super) fn load_api() -> Result<Api, String> {
        let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let dll_name = "CH347DLLA64.dll";
        let mut candidates: Vec<PathBuf> = [
            std::env::current_exe()
                .ok()
                .and_then(|p| p.parent().map(|d| d.join(dll_name))),
            Some(manifest_dir.join("resources").join(dll_name)),
            std::env::var("CH347_DLL_PATH").ok().map(PathBuf::from),
        ]
        .into_iter()
        .flatten()
        .collect();
        // 兜底：按名字走系统搜索（PATH）
        candidates.push(PathBuf::from(dll_name));
        load_first(&candidates)
    }

    fn load_first(candidates: &[PathBuf]) -> Result<Api, String> {
        let mut last_err = String::from("no candidate path");
        for path in candidates {
            if path.file_name().map(|n| n != path.as_os_str()).unwrap_or(false) && !path.is_file() {
                last_err = format!("not found: {}", path.display());
                continue;
            }
            unsafe {
                match Library::new(path) {
                    Ok(lib) => {
                        unsafe fn sym<T: Copy>(lib: &Library, name: &[u8]) -> Result<T, String> {
                            unsafe {
                                lib.get(name)
                                    .map(|f| *f)
                                    .map_err(|e| format!("missing export {}: {}", String::from_utf8_lossy(name), e))
                            }
                        }
                        let api = Api {
                            open_device_raw: sym(&lib, b"CH347OpenDevice")?,
                            close_device_raw: sym(&lib, b"CH347CloseDevice")?,
                            get_serial_number_raw: sym(&lib, b"CH347GetSerialNumber")?,
                            get_device_infor_raw: sym(&lib, b"CH347GetDeviceInfor")?,
                            get_chip_type_raw: sym(&lib, b"CH347GetChipType")?,
                            set_device_notify_raw: sym(&lib, b"CH347SetDeviceNotify")?,
                            i2c_set_raw: sym(&lib, b"CH347I2C_Set")?,
                            stream_i2c_raw: sym(&lib, b"CH347StreamI2C")?,
                            stream_i2c_ret_ack_raw: lib.get(b"CH347StreamI2C_RetACK").ok().map(|f| *f),
                            i2c_set_ignore_nack_raw: lib.get(b"CH347I2C_SetIgnoreNack").ok().map(|f| *f),
                            spi_init_raw: sym(&lib, b"CH347SPI_Init")?,
                            spi_set_frequency_raw: sym(&lib, b"CH347SPI_SetFrequency")?,
                            spi_set_data_bits_raw: sym(&lib, b"CH347SPI_SetDataBits")?,
                            spi_write_raw: sym(&lib, b"CH347SPI_Write")?,
                            spi_write_read_raw: sym(&lib, b"CH347SPI_WriteRead")?,
                            i2c_set_stretch_raw: sym(&lib, b"CH347I2C_SetStretch")?,
                            i2c_set_delay_ms_raw: sym(&lib, b"CH347I2C_SetDelaymS")?,
                            gpio_get_raw: sym(&lib, b"CH347GPIO_Get")?,
                            gpio_set_raw: sym(&lib, b"CH347GPIO_Set")?,
                            _lib: lib,
                        };
                        return Ok(api);
                    }
                    Err(e) => last_err = format!("load {}: {}", path.display(), e),
                }
            }
        }
        Err(last_err)
    }

    impl Api {
        pub unsafe fn open_device(&self, index: u32) -> bool {
            unsafe { !(self.open_device_raw)(index).is_null() }
        }
        pub unsafe fn close_device(&self, index: u32) -> i32 {
            unsafe { (self.close_device_raw)(index) }
        }
        pub unsafe fn query_device_info(&self, index: u32) -> Result<DeviceInfo, String> {
            unsafe {
                let mut serial = [0u8; 64];
                if (self.get_serial_number_raw)(index, serial.as_mut_ptr()) == 0 {
                    return Err("读取序列号失败".into());
                }
                let mut infor = DeviceInforS {
                    i_index: 0,
                    device_path: [0; 260],
                    usb_class: 0,
                    func_type: 0,
                    device_id: [0; 64],
                    chip_mode: 0,
                    dev_handle: std::ptr::null_mut(),
                    bulk_out_endp_max_size: 0,
                    bulk_in_endp_max_size: 0,
                    usb_speed_type: 0,
                    ch347_if_num: 0,
                    data_up_endp: 0,
                    data_dn_endp: 0,
                    product_string: [0; 64],
                    manufacturer_string: [0; 64],
                    write_timeout: 0,
                    read_timeout: 0,
                    func_desc_str: [0; 64],
                    firmware_ver: 0,
                };
                if (self.get_device_infor_raw)(index, &mut infor) == 0 {
                    return Err("读取设备信息失败".into());
                }
                let chip_type = (self.get_chip_type_raw)(index);
                Ok(DeviceInfo {
                    index,
                    serial_number: super::cstr(&serial),
                    chip_type,
                    chip_type_name: super::chip_type_name(chip_type),
                    usb_class: infor.usb_class,
                    func_type: infor.func_type,
                    chip_mode: infor.chip_mode,
                    if_num: infor.ch347_if_num,
                    func_desc: super::cstr(&infor.func_desc_str),
                    product: super::cstr(&infor.product_string),
                })
            }
        }
        pub unsafe fn set_device_notify(
            &self,
            index: u32,
            name: *const u8,
            cb: Option<unsafe extern "system" fn(ULONG)>,
        ) -> i32 {
            unsafe { (self.set_device_notify_raw)(index, name, cb) }
        }
        pub unsafe fn i2c_set(&self, index: u32, mode: u32) -> i32 {
            unsafe { (self.i2c_set_raw)(index, mode) }
        }
        pub unsafe fn stream_i2c(
            &self,
            index: u32,
            wlen: u32,
            wbuf: *const c_void,
            rlen: u32,
            rbuf: *mut c_void,
        ) -> i32 {
            unsafe { (self.stream_i2c_raw)(index, wlen, wbuf, rlen, rbuf) }
        }
        /// 旧版库无此导出时返回 None（上层回退 stream_i2c）
        pub unsafe fn stream_i2c_ret_ack(
            &self,
            index: u32,
            wlen: u32,
            wbuf: *const c_void,
            rlen: u32,
            rbuf: *mut c_void,
            ack: &mut ULONG,
        ) -> Option<i32> {
            self.stream_i2c_ret_ack_raw
                .map(|f| unsafe { f(index, wlen, wbuf, rlen, rbuf, ack) })
        }
        pub unsafe fn i2c_set_ignore_nack(&self, index: u32, mode: u8) -> Option<i32> {
            self.i2c_set_ignore_nack_raw.map(|f| unsafe { f(index, mode) })
        }
        pub unsafe fn i2c_set_stretch(&self, index: u32, enable: i32) -> i32 {
            unsafe { (self.i2c_set_stretch_raw)(index, enable) }
        }
        pub unsafe fn i2c_set_delay_ms(&self, index: u32, ms: u32) -> i32 {
            unsafe { (self.i2c_set_delay_ms_raw)(index, ms) }
        }
        pub unsafe fn spi_init(&self, index: u32, cfg: &SpiCfgS) -> i32 {
            unsafe { (self.spi_init_raw)(index, cfg) }
        }
        pub unsafe fn spi_set_frequency(&self, index: u32, hz: u32) -> i32 {
            unsafe { (self.spi_set_frequency_raw)(index, hz) }
        }
        pub unsafe fn spi_set_data_bits(&self, index: u32, bits: u8) -> i32 {
            unsafe { (self.spi_set_data_bits_raw)(index, bits) }
        }
        pub unsafe fn spi_write(&self, index: u32, csctl: u32, len: u32, step: u32, buf: *const c_void) -> i32 {
            unsafe { (self.spi_write_raw)(index, csctl, len, step, buf) }
        }
        pub unsafe fn spi_write_read(
            &self,
            index: u32,
            csctl: u32,
            wlen: u32,
            wbuf: *const c_void,
            rlen: u32,
            rbuf: *mut c_void,
        ) -> i32 {
            unsafe { (self.spi_write_read_raw)(index, csctl, wlen, wbuf, rlen, rbuf) }
        }
        pub unsafe fn gpio_get(&self, index: u32, dir: &mut u8, data: &mut u8) -> i32 {
            unsafe { (self.gpio_get_raw)(index, dir, data) }
        }
        pub unsafe fn gpio_set(&self, index: u32, enable: u8, dir_out: u8, data_out: u8) -> i32 {
            unsafe { (self.gpio_set_raw)(index, enable, dir_out, data_out) }
        }
    }
}

// ============================ Linux 实现 ============================
// 官方 libch347.so 为 fd 制（CH347OpenDevice("/dev/usb/ch34x_pis0") → fd），
// 无序列号/通知/设备信息接口；index → 设备路径按枚举排序映射，fd 由本层维护。

#[cfg(target_os = "linux")]
mod imp {
    use super::*;
    use std::collections::HashMap;
    use std::ffi::{c_char, CString};

    /// C99 bool（1 字节）
    type Lbool = u8;

    pub struct Api {
        _lib: Library,
        open_path_raw: unsafe extern "C" fn(*const c_char) -> i32,
        close_fd_raw: unsafe extern "C" fn(i32) -> Lbool,
        set_timeout_raw: unsafe extern "C" fn(i32, u32, u32) -> Lbool,
        get_chip_type_raw: unsafe extern "C" fn(i32, *mut i32) -> Lbool,
        i2c_set_raw: unsafe extern "C" fn(i32, i32) -> Lbool,
        stream_i2c_raw: unsafe extern "C" fn(i32, i32, *mut c_void, i32, *mut c_void) -> Lbool,
        stream_i2c_ret_ack_raw:
            Option<unsafe extern "C" fn(i32, i32, *mut c_void, i32, *mut c_void, *mut i32) -> Lbool>,
        i2c_set_ignore_nack_raw: Option<unsafe extern "C" fn(i32, u8) -> Lbool>,
        i2c_set_stretch_raw: Option<unsafe extern "C" fn(i32, bool) -> Lbool>,
        i2c_set_delay_ms_raw: Option<unsafe extern "C" fn(i32, i32) -> Lbool>,
        spi_init_raw: unsafe extern "C" fn(i32, *mut SpiCfgS) -> Lbool,
        spi_set_frequency_raw: unsafe extern "C" fn(i32, u32) -> Lbool,
        spi_set_data_bits_raw: unsafe extern "C" fn(i32, u8) -> Lbool,
        spi_write_raw: unsafe extern "C" fn(i32, bool, u8, i32, i32, *mut c_void) -> Lbool,
        spi_write_read_raw: unsafe extern "C" fn(i32, bool, u8, i32, *mut c_void) -> Lbool,
        gpio_get_raw: unsafe extern "C" fn(i32, *mut u8, *mut u8) -> Lbool,
        gpio_set_raw: unsafe extern "C" fn(i32, u8, u8, u8) -> Lbool,
        fds: Mutex<HashMap<u32, i32>>,
    }

    /// 枚举 /dev 下的 ch34x_pis 设备节点（内核驱动 ch34x_pis.ko 经 usb_register_dev 创建于 /dev/usb）
    fn scan_dev_paths() -> Vec<PathBuf> {
        let mut v: Vec<PathBuf> = Vec::new();
        for dir in ["/dev/usb", "/dev"] {
            if let Ok(rd) = std::fs::read_dir(dir) {
                for e in rd.flatten() {
                    if e.file_name().to_string_lossy().starts_with("ch34x_pis") {
                        v.push(e.path());
                    }
                }
            }
            if !v.is_empty() {
                break;
            }
        }
        v.sort();
        v
    }

    pub(super) fn load_api() -> Result<Api, String> {
        let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let so_name = "libch347.so";
        let mut candidates: Vec<PathBuf> = [
            std::env::current_exe()
                .ok()
                .and_then(|p| p.parent().map(|d| d.join(so_name))),
            Some(manifest_dir.join("resources").join(so_name)),
            std::env::var("CH347_LIB_PATH").ok().map(PathBuf::from),
            std::env::var("CH347_DLL_PATH").ok().map(PathBuf::from),
        ]
        .into_iter()
        .flatten()
        .collect();
        // 兜底：按名字走系统搜索（LD_LIBRARY_PATH）
        candidates.push(PathBuf::from(so_name));
        load_first(&candidates)
    }

    fn load_first(candidates: &[PathBuf]) -> Result<Api, String> {
        let mut last_err = String::from("no candidate path");
        for path in candidates {
            if path.file_name().map(|n| n != path.as_os_str()).unwrap_or(false) && !path.is_file() {
                last_err = format!("not found: {}", path.display());
                continue;
            }
            unsafe {
                match Library::new(path) {
                    Ok(lib) => {
                        unsafe fn sym<T: Copy>(lib: &Library, name: &[u8]) -> Result<T, String> {
                            unsafe {
                                lib.get(name)
                                    .map(|f| *f)
                                    .map_err(|e| format!("missing export {}: {}", String::from_utf8_lossy(name), e))
                            }
                        }
                        let api = Api {
                            open_path_raw: sym(&lib, b"CH347OpenDevice")?,
                            close_fd_raw: sym(&lib, b"CH347CloseDevice")?,
                            set_timeout_raw: sym(&lib, b"CH34xSetTimeout")?,
                            get_chip_type_raw: sym(&lib, b"CH34x_GetChipType")?,
                            i2c_set_raw: sym(&lib, b"CH347I2C_Set")?,
                            stream_i2c_raw: sym(&lib, b"CH347StreamI2C")?,
                            stream_i2c_ret_ack_raw: lib.get(b"CH347StreamI2C_RetAck").ok().map(|f| *f),
                            i2c_set_ignore_nack_raw: lib.get(b"CH347I2C_SetIgnoreNack").ok().map(|f| *f),
                            i2c_set_stretch_raw: lib.get(b"CH347I2C_SetStretch").ok().map(|f| *f),
                            i2c_set_delay_ms_raw: lib.get(b"CH347I2C_SetDelaymS").ok().map(|f| *f),
                            spi_init_raw: sym(&lib, b"CH347SPI_Init")?,
                            spi_set_frequency_raw: sym(&lib, b"CH347SPI_SetFrequency")?,
                            spi_set_data_bits_raw: sym(&lib, b"CH347SPI_SetDataBits")?,
                            spi_write_raw: sym(&lib, b"CH347SPI_Write")?,
                            spi_write_read_raw: sym(&lib, b"CH347SPI_WriteRead")?,
                            gpio_get_raw: sym(&lib, b"CH347GPIO_Get")?,
                            gpio_set_raw: sym(&lib, b"CH347GPIO_Set")?,
                            fds: Mutex::new(HashMap::new()),
                            _lib: lib,
                        };
                        return Ok(api);
                    }
                    Err(e) => last_err = format!("load {}: {}", path.display(), e),
                }
            }
        }
        Err(last_err)
    }

    impl Api {
        fn fd(&self, index: u32) -> Option<i32> {
            self.fds.lock().ok().and_then(|m| m.get(&index).copied())
        }

        pub unsafe fn open_device(&self, index: u32) -> bool {
            let Some(path) = scan_dev_paths().into_iter().nth(index as usize) else {
                return false;
            };
            let Ok(c) = CString::new(path.to_string_lossy().as_bytes().to_vec()) else {
                return false;
            };
            let fd = unsafe { (self.open_path_raw)(c.as_ptr()) };
            if fd < 0 {
                return false;
            }
            // 官方 demo：ch34x_pis 节点打开后须设置读写超时
            let _ = unsafe { (self.set_timeout_raw)(fd, 2000, 2000) };
            if let Ok(mut m) = self.fds.lock() {
                m.insert(index, fd);
            }
            true
        }

        pub unsafe fn close_device(&self, index: u32) -> i32 {
            let fd = self.fds.lock().ok().and_then(|mut m| m.remove(&index));
            match fd {
                Some(f) => unsafe { (self.close_fd_raw)(f) as i32 },
                None => 0,
            }
        }

        pub unsafe fn query_device_info(&self, index: u32) -> Result<DeviceInfo, String> {
            let fd = self.fd(index).ok_or("设备未打开")?;
            let mut t: i32 = -1;
            if unsafe { (self.get_chip_type_raw)(fd, &mut t) } == 0 {
                return Err("读取芯片型号失败".into());
            }
            let chip_type = t.clamp(0, 255) as u8;
            // Linux 库无序列号接口，以设备节点路径作为跨会话标识
            let serial = scan_dev_paths()
                .into_iter()
                .nth(index as usize)
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default();
            Ok(DeviceInfo {
                index,
                serial_number: serial,
                chip_type,
                chip_type_name: super::chip_type_name(chip_type),
                usb_class: 0,
                func_type: 0,
                chip_mode: 0,
                if_num: 0,
                func_desc: String::new(),
                product: "CH347 (libch347)".into(),
            })
        }

        /// Linux 库无通知接口：注册为空操作（设备变更需手动刷新列表）
        pub unsafe fn set_device_notify(
            &self,
            _index: u32,
            _name: *const u8,
            _cb: Option<unsafe extern "system" fn(ULONG)>,
        ) -> i32 {
            1
        }

        pub unsafe fn i2c_set(&self, index: u32, mode: u32) -> i32 {
            let Some(fd) = self.fd(index) else { return 0 };
            unsafe { (self.i2c_set_raw)(fd, mode as i32) as i32 }
        }

        pub unsafe fn stream_i2c(
            &self,
            index: u32,
            wlen: u32,
            wbuf: *const c_void,
            rlen: u32,
            rbuf: *mut c_void,
        ) -> i32 {
            let Some(fd) = self.fd(index) else { return 0 };
            unsafe { (self.stream_i2c_raw)(fd, wlen as i32, wbuf as *mut _, rlen as i32, rbuf) as i32 }
        }

        pub unsafe fn stream_i2c_ret_ack(
            &self,
            index: u32,
            wlen: u32,
            wbuf: *const c_void,
            rlen: u32,
            rbuf: *mut c_void,
            ack: &mut ULONG,
        ) -> Option<i32> {
            let fd = self.fd(index)?;
            let f = self.stream_i2c_ret_ack_raw?;
            let mut a: i32 = 0;
            let res = unsafe { f(fd, wlen as i32, wbuf as *mut _, rlen as i32, rbuf, &mut a) };
            *ack = a.max(0) as ULONG;
            Some(res as i32)
        }

        pub unsafe fn i2c_set_ignore_nack(&self, index: u32, mode: u8) -> Option<i32> {
            let fd = self.fd(index)?;
            let f = self.i2c_set_ignore_nack_raw?;
            Some(unsafe { f(fd, mode) as i32 })
        }

        pub unsafe fn i2c_set_stretch(&self, index: u32, enable: i32) -> i32 {
            let Some(fd) = self.fd(index) else { return 0 };
            match self.i2c_set_stretch_raw {
                Some(f) => unsafe { f(fd, enable != 0) as i32 },
                None => 1,
            }
        }

        pub unsafe fn i2c_set_delay_ms(&self, index: u32, ms: u32) -> i32 {
            let Some(fd) = self.fd(index) else { return 0 };
            match self.i2c_set_delay_ms_raw {
                Some(f) => unsafe { f(fd, ms as i32) as i32 },
                None => 1,
            }
        }

        pub unsafe fn spi_init(&self, index: u32, cfg: &SpiCfgS) -> i32 {
            let Some(fd) = self.fd(index) else { return 0 };
            unsafe { (self.spi_init_raw)(fd, cfg as *const SpiCfgS as *mut SpiCfgS) as i32 }
        }

        pub unsafe fn spi_set_frequency(&self, index: u32, hz: u32) -> i32 {
            let Some(fd) = self.fd(index) else { return 0 };
            unsafe { (self.spi_set_frequency_raw)(fd, hz) as i32 }
        }

        pub unsafe fn spi_set_data_bits(&self, index: u32, bits: u8) -> i32 {
            let Some(fd) = self.fd(index) else { return 0 };
            unsafe { (self.spi_set_data_bits_raw)(fd, bits) as i32 }
        }

        pub unsafe fn spi_write(&self, index: u32, csctl: u32, len: u32, step: u32, buf: *const c_void) -> i32 {
            let Some(fd) = self.fd(index) else { return 0 };
            unsafe { (self.spi_write_raw)(fd, false, csctl as u8, len as i32, step as i32, buf as *mut _) as i32 }
        }

        pub unsafe fn spi_write_read(
            &self,
            index: u32,
            csctl: u32,
            wlen: u32,
            wbuf: *const c_void,
            rlen: u32,
            rbuf: *mut c_void,
        ) -> i32 {
            let Some(fd) = self.fd(index) else { return 0 };
            // Linux 版为单缓冲全双工（iLength 字节同时收发）：写区拷入、读区 0xFF 填充，完成后回拷
            let total = wlen.max(rlen) as usize;
            let mut buf = vec![0xFFu8; total];
            if wlen > 0 {
                std::ptr::copy_nonoverlapping(wbuf as *const u8, buf.as_mut_ptr(), wlen as usize);
            }
            let res = unsafe { (self.spi_write_read_raw)(fd, false, csctl as u8, total as i32, buf.as_mut_ptr() as *mut _) };
            if res != 0 && rlen > 0 {
                std::ptr::copy_nonoverlapping(buf.as_ptr(), rbuf as *mut u8, rlen as usize);
            }
            res as i32
        }

        pub unsafe fn gpio_get(&self, index: u32, dir: &mut u8, data: &mut u8) -> i32 {
            let Some(fd) = self.fd(index) else { return 0 };
            unsafe { (self.gpio_get_raw)(fd, dir, data) as i32 }
        }

        pub unsafe fn gpio_set(&self, index: u32, enable: u8, dir_out: u8, data_out: u8) -> i32 {
            let Some(fd) = self.fd(index) else { return 0 };
            unsafe { (self.gpio_set_raw)(fd, enable, dir_out, data_out) as i32 }
        }
    }
}

pub use imp::Api;

static API: OnceLock<Mutex<Result<Api, String>>> = OnceLock::new();

pub fn api() -> Result<std::sync::MutexGuard<'static, Result<Api, String>>, String> {
    let cell = API.get_or_init(|| Mutex::new(imp::load_api()));
    cell.lock().map_err(|_| "api lock poisoned".to_string())
}

/// 已连接设备索引集合：I2C/SPI/GPIO 操作前必须校验，避免对无效句柄原生崩溃
static OPENED: OnceLock<Mutex<std::collections::HashSet<u32>>> = OnceLock::new();

fn opened_set() -> &'static Mutex<std::collections::HashSet<u32>> {
    OPENED.get_or_init(|| Mutex::new(std::collections::HashSet::new()))
}

pub fn mark_opened(index: u32) {
    if let Ok(mut s) = opened_set().lock() {
        s.insert(index);
    }
}

pub fn mark_closed(index: u32) {
    if let Ok(mut s) = opened_set().lock() {
        s.remove(&index);
    }
}

pub fn is_opened(index: u32) -> bool {
    opened_set().lock().map(|s| s.contains(&index)).unwrap_or(false)
}

/// USB 驱动偶发卡死后自愈：关闭重开设备并复位各模块的会话状态
pub fn recover(index: u32) -> Result<(), String> {
    let _ = crate::commands::with_api(|api| unsafe { api.close_device(index); Ok::<(), String>(()) });
    mark_closed(index);
    crate::exio::mark_closed();
    crate::lcd::mark_closed();
    crate::commands::with_api(|api| unsafe {
        if !api.open_device(index) {
            return Err("设备重连失败（请手动断开重连）".into());
        }
        crate::commands::query_info(api, index).map(|_| ())
    })
    .and_then(|_| {
        mark_opened(index);
        Ok(())
    })
}

static NOTIFY_ARMED: AtomicBool = AtomicBool::new(false);

pub fn notify_armed() -> bool {
    NOTIFY_ARMED.load(Ordering::SeqCst)
}

pub fn mark_notify_armed() {
    NOTIFY_ARMED.store(true, Ordering::SeqCst);
}

pub extern "system" fn notify_callback(event: ULONG) {
    use tauri::Emitter;
    if let Some(app) = crate::APP_HANDLE.get() {
        let evt = if event == DEVICE_ARRIVAL { "arrived" } else { "removed" };
        let _ = app.emit("ch347-device-changed", evt);
    }
}

// Windows 下隐藏控制台窗口（debug 版同样不弹终端；日志走 UI/MCP，不依赖 stdout）；
// 其它平台该属性无效，用 cfg_attr 保持源码跨平台一致
#![cfg_attr(windows, windows_subsystem = "windows")]

fn main() {
    ch347_toolbox_lib::run()
}

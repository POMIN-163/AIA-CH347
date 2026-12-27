# AIA-CH347 Debugger

面向 AI Agent 的 USB 多功能硬件调试器：**CH347F** 高速 USB 桥 + **STM32F030** 扩展桥（EXIO）+ 板载 LCD 与受控电源，配套 Tauri 2 上位机 `ch347-toolbox`，并内嵌 **MCP 服务器（41 个工具）**——让大模型/Agent 通过标准 MCP 协议直接操作真实硬件（I2C/SPI/UART/GPIO/SWD/电源/LCD/扩展 IO）。

> 设计初衷（ALL in AI）：传统调试器面向人设计 GUI；本项目反过来——**先把全部硬件能力封装成 Agent 可调用的工具，GUI 只是同一套核心的另一个入口**。AI 助手连接本调试器后可以自主完成"接传感器→扫描总线→读数据"、"烧录固件→验证→复位运行"这类闭环操作。

## 仓库结构

```
AIA-CH347/
├── ch347-toolbox/      # 上位机（Tauri 2 + React TS + Rust）
│   ├── src/            #   前端：9 个功能面板
│   └── src-tauri/      #   后端：CH347DLL FFI / EXIO 协议 / OpenOCD / MCP 服务器
├── Code/               # EXIO 固件（STM32F030，STM32CubeIDE/CMake 工程）
├── Hardware/           # 硬件工程资料（嘉立创 epro2、引脚定义、实物图）
└── CLAUDE.md           # 面向 Agent 的实机操作行为约束（调用 MCP 工具前必读）
```

## 硬件组成

硬件工程见 `Hardware/`（主板工程 `ProPrj_AI调试器-CH347_2026-11-09.epro2`、引脚定义、实物图）。

```mermaid
flowchart TB
    APP["PC 上位机<br/>ch347-toolbox（内嵌 MCP 服务器）"]
    subgraph BOARD["AIA-CH347 调试器主板"]
        direction TB
        LCD["ST7789 1.47寸 LCD<br/>172×320（板载）"]
        PWR["SY6280AAC ×2<br/>5V / 3.3V 电源电子开关"]
        CH347["CH347F<br/>USB2.0 高速桥<br/>UART×2 · I2C · SPI · GPIO · SWD"]
        SW["CH442Q 模拟开关<br/>SWD 二选一路由"]
        STM32["STM32F030K6T6（EXIO 固件）<br/>I2C 从机 0x6F · CH1-8 扩展<br/>IO / PWM / ADC"]
    end
    CONN["对外接口排针<br/>调试组 <br/>BOOT · RST · TCK · TMS<br/>TXD0/RXD0 · 5V<br/> 扩展组 <br/>CH1 - CH8 · 3.3V<br/> 顶部组 <br/>SDA · SCL · TXD1/RXD1 · 3.3V"]
    DUT["外部目标板 DUT<br/>（任意 MCU）"]
    SEN["I2C / SPI 外设<br/>（如 AHT20）"]

    APP <-->|"USB 2.0 高速"| CH347
    CH347 -->|"SPI 60MHz（DC=GPIO3 背光=GPIO0）"| LCD
    CH347 -->|"GPIO1/GPIO2 使能"| PWR
    CH347 <-->|"I2C 0x6F（8 字节帧）"| STM32
    CH347 -->|"SWDIO=GPIO4 · SWCLK=GPIO7"| SW
    STM32 -->|"SW_SWD=PA12 切换"| SW
    SW -.->|"复位/Bootloader 时连板载"| STM32
    SW -->|"固件运行时 → 外部 SWD"| CONN
    PWR -->|"5V / 3.3V 受控输出"| CONN
    STM32 -->|"RST_O=PA0 · BOOT_O=PA1（极性/驱动可配）"| CONN
    STM32 -->|"CH1-8 扩展通道"| CONN
    CH347 -->|"UART×2 · I2C · SPI 直通"| CONN
    CONN -->|"SWD + RST + BOOT + 供电"| DUT
    CONN --> SEN

    classDef host fill:#dae8fc,stroke:#6c8ebf
    classDef chip fill:#d5e8d4,stroke:#82b366
    classDef analog fill:#e1d5e7,stroke:#9673a6
    classDef port fill:#fff2cc,stroke:#d6b656
    classDef power fill:#f8cecc,stroke:#b85450
    class APP,DUT,SEN host
    class CH347,STM32 chip
    class SW analog
    class CONN port
    class LCD,PWR power
```

### 核心器件

| 器件             | 角色                                                                                                      |
| ---------------- | --------------------------------------------------------------------------------------------------------- |
| CH347F           | USB2.0 高速桥：双 UART、I2C、SPI、GPIO、SWD/JTAG 直通 PC                                                  |
| STM32F030K6T6    | **EXIO 扩展桥固件**：I2C 从机 0x6F，提供 CH1-8 扩展通道（IO/PWM/ADC）、目标板 RST/BOOT 控制、SWD 路由切换 |
| ST7789 1.47" LCD | 板载状态/演示屏（172×320，SPI 60MHz）                                                                     |
| SY6280AAC ×2     | 对外 5V / 3.3V 电源电子开关（过流保护，软件控制通断）                                                     |
| CH442Q 模拟开关  | SWD 二选一路由：复位/Bootloader 态 → 板载 STM32；固件运行态 → 外部目标板                                  |

### CH347 GPIO 分配

| GPIO | 功能          | GPIO | 功能             |
| ---- | ------------- | ---- | ---------------- |
| 0    | LCD 背光      | 4    | SWDIO            |
| 1    | 5V 输出使能   | 5    | 板载 STM32 NRST  |
| 2    | 3.3V 输出使能 | 6    | 板载 STM32 BOOT0 |
| 3    | LCD DC        | 7    | SWCLK            |

### 对外接口（三组排针，详见 `Hardware/引脚定义.txt`）

- **扩展 IO 组（10P）**：CH1–CH8、3.3V、GND —— CH1-4 多功能（IO/PWM/ADC），CH5-8 普通 IO
- **调试组（10P）**：BOOT、RST、TCK(SWCLK)、TMS(SWDIO)、TXD0/RXD0、5V×2、GND×2 —— 接目标板
- **顶部组（8P）**：SDA/SCL（I2C 直通 CH347）、TXD1/RXD1、3.3V×2、GND×2

### 硬件设计思路

1. **为什么加 EXIO（STM32）**：CH347 的 GPIO 数量与功能有限（无 ADC/PWM）。板载小 MCU 作为"I2C 从机协处理器"补齐：8 路扩展通道 + 目标板复位/Boot 电平控制，且不占用 PC 侧资源——对上位机只是一个 0x6F 的 I2C 设备。
2. **SWD 模拟开关（CH442Q）**：一套 SWD 线复用两个对象。复位/Bootloader 时默认路由到**板载 STM32**（自烧录），固件启动后拉 `SW_SWD(PA12)` 切到**外部目标板**（对外调试）。因此"固件运行中连不上板载 SWD"是设计行为而非故障。
3. **电源电子开关**：目标板 5V/3.3V 供电由软件通断，配合电流保护，避免调试事故。
4. **目标控制线（RST_O/BOOT_O）可配**：推挽/开漏（固件 OTYPER 运行时切换）× 高/低有效（上位机按目标板属性持久化）。低电平复位的 MCU 建议开漏，推挽会与其复位电路顶撞、干扰 SWD 烧录。

## 固件设计（EXIO 协议）

`Code/` 为 STM32F030 工程（业务逻辑在 `User/user_main.c`）。I2C 从机（默认 0x6F，可改写持久化），**8 字节定长帧**：写 `[cmd, a1..a7]`，重复起始读回 `[status, ...]`，`status=0` 即成功。

| 命令                              | 码        | 说明                                                                       |
| --------------------------------- | --------- | -------------------------------------------------------------------------- |
| ONLINE                            | 0x02      | 0xAA→回显 0x55（在线探测）                                                 |
| CHx_CFG                           | 0x03      | 通道模式（1=IO 2=PWM 3=ADC；CH5-8 仅 IO）                                  |
| IO_CFG / IO_SET / IO_TOG / IO_GET | 0x11–0x14 | 方向/上下拉、输出、翻转、读电平                                            |
| PWM_CFG / PWM_EN                  | 0x21/0x22 | 频率 10–480kHz + 占空比，启停                                              |
| ADC_GET                           | 0x31      | 12bit，返回 raw                                                            |
| RSTO_SET / BOOTO_SET              | 0x41/0x42 | 目标 RST/BOOT 电平                                                         |
| OUT_CFG                           | 0x43      | RST/BOOT 输出推挽↔开漏（RAM 态，复位回默认：RST_O=开漏+上拉、BOOT_O=推挽） |
| OUT_STATE                         | 0x44      | 读回 ODR/IDR（实际线电平）/驱动类型                                        |
| ADDR_SET / CFGMODE_SET            | 0x91/0x92 | 改 I2C 地址（须先进入配置模式，热切换不复位）                              |

固件思路：**无状态简单同步帧**，任何命令一问一答完成；配置类（地址）单独走配置模式门禁防止误触发；输出驱动属性不落 Flash（RAM 态），由上位机在每次检测到在线后自动重下发——固件保持极简，复杂度放在上位机。

## 软件设计

```mermaid
flowchart TD
    AGENT["AI Agent<br/>（Claude / 其他 MCP 客户端）"]
    subgraph APP["ch347-toolbox（Tauri 2 + React + Rust）"]
        direction TB
        UI["React 前端 · 9 面板<br/>电源/控制 · 扩展IO · LCD · UART · I2C · SPI · GPIO · SWD · MCP"]
        APITS["api.ts（invoke 封装 + 浏览器 mock）· deviceStore"]
        CMDS["Tauri 命令层<br/>lib.rs invoke_handler 注册"]
        CORE["核心层 *_core（唯一实现，UI 与 MCP 共用）<br/>board · exio · lcd · swd · serial · commands"]
        INFRA["基础设施：with_api 全局互斥（禁重入）<br/>with_hw_retry（USB 卡死自动重连）<br/>原子动作 → 组合动作分层"]
        MCP["MCP 服务器 mcp.rs<br/>streamable HTTP + Bearer · 40 工具"]
        SYS["CH347DLL（FFI）· OpenOCD 子进程<br/>exio.json / mcp.json 持久化"]
    end
    HW["AIA-CH347 硬件"]

    UI --> CMDS
    APITS -.- UI
    CMDS --> CORE
    MCP -->|"复用同一核心"| CORE
    CORE -.- INFRA
    CORE --> SYS
    AGENT -->|"HTTP + Bearer"| MCP
    SYS -->|"USB"| HW

    classDef ext fill:#f5f5f5,stroke:#666666
    classDef front fill:#dae8fc,stroke:#6c8ebf
    classDef mid fill:#d5e8d4,stroke:#82b366
    classDef key fill:#ffe6cc,stroke:#d79b00
    classDef mcp fill:#e1d5e7,stroke:#9673a6
    class AGENT,HW ext
    class UI,APITS front
    class CMDS,SYS mid
    class CORE,INFRA key
    class MCP mcp
```

**一键烧录与 SWD 路由切换流程：**

```mermaid
flowchart LR
    S1["① 进入 Bootloader<br/>BOOT0（GPIO6）=1<br/>NRST（GPIO5）低脉冲<br/>复位态：模拟开关默认路由板载"]
    S2["② OpenOCD 烧录（halt_only）<br/>init; halt;<br/>flash write_image erase;<br/>verify_image; shutdown<br/>避开 reset halt 在 F030 超时"]
    S3["③ 恢复运行<br/>BOOT0=0 · NRST 脉冲<br/>等 500ms（I2C 从机启动）"]
    S4["④ 对外调试就绪<br/>固件置 SW_SWD（PA12）=1<br/>模拟开关切至外部 SWD"]
    S1 --> S2 --> S3 --> S4

    N1["坑：WCH openocd 的 reset 动作可能拉低某 GPIO 并遗留，<br/>若接 NRST 会把芯片按在复位里（examine 正常但 halt 超时）<br/>→ 全流程不触发 reset；解锁 = BOOT 置低 + NRST 脉冲"]
    N2["烧录后输出驱动配置回硬件默认<br/>→ 上位机 exio_online 后自动重下发保存配置"]
    S2 -.- N1
    S4 -.- N2

    classDef step fill:#dae8fc,stroke:#6c8ebf
    classDef warn fill:#fff2cc,stroke:#d6b656
    class S1,S2,S3,S4 step
    class N1,N2 warn
```

### 模块（`ch347-toolbox/src-tauri/src/`）

| 文件          | 职责                                                                                         |
| ------------- | -------------------------------------------------------------------------------------------- |
| `ch347.rs`    | CH347DLL 的 Rust FFI（unsafe 封装）                                                          |
| `commands.rs` | 基础传输命令 + `with_api`（全局互斥）+ `with_hw_retry`（USB 卡死自动 close/reopen 重试一次） |
| `board.rs`    | 电源/板载 BOOT/RST/一键烧录（原子动作 → 组合动作分层）                                       |
| `exio.rs`     | EXIO 协议全量实现 + `exio.json` 持久化（地址、输出极性/驱动）                                |
| `lcd.rs`      | ST7789 驱动、整屏图片、GIF 逐帧播放（约 18fps，可中止）                                      |
| `swd.rs`      | OpenOCD 子进程封装（探测/烧录，halt_only 路线）                                              |
| `mcp.rs`      | 内嵌 MCP 服务器：rmcp + streamable HTTP + Bearer 鉴权，40 工具                               |

前端 `src/`：9 面板（电源/控制、扩展IO、LCD、UART、I2C、SPI、GPIO、SWD、MCP）；`api.ts` 自带浏览器 mock，无硬件也能跑通全部 UI 逻辑。

### 设计思路

1. **core 函数唯一实现**：每个硬件操作只有一份同步 `*_core` 实现，Tauri 命令（GUI）与 MCP 工具（Agent）都只是薄封装——能力永不漂移，GUI 有的 Agent 全有。
2. **硬件动作分层**：原子动作（`boot_pin_set`、`rst_pin_pulse`）→ 组合动作（`enter_bootloader`、`run_firmware`、一键烧录）。改引脚只动一处，所有入口同步生效（曾因此踩坑后定规）。
3. **自愈**：Windows 驱动长驻偶发 USB 卡死，`with_hw_retry` 按错误特征自动重连重试一次；STM32 复位后固定等 500ms 再碰 I2C（半启动态访问会崩驱动）。
4. **halt_only 烧录路线**：F030 上 OpenOCD `program` 内置的 reset halt 必超时，改为 `init; halt; flash write_image erase; verify_image; shutdown` 单条脚本，全程不触发 reset（也避开 WCH 驱动把 GPIO 当 TRST 拉低遗留的坑）。
5. **属性分层**：目标板属性（极性）存上位机 json；电气属性（推挽/开漏）下发固件并在每次在线后自动重应用。

## 使用

### 构建与运行

跨平台：前端与 Rust 业务代码完全平台无关，平台差异只封装在 `src-tauri/src/ch347.rs`（官方库加载——Windows `CH347DLLA64.dll` / Linux `libch347.so`，均随源码在 `src-tauri/resources/`）；`serial.rs` 仅 COM 口友好名来源、`swd.rs` 仅 OpenOCD 可执行名不同。

```bash
cd ch347-toolbox
npm install
npm run tauri dev      # 开发（自动起 vite，端口 4473）
npm run tauri build    # 正式构建 → src-tauri/target/release/bundle/
```

> 纯 `cargo build` 默认启用 custom-protocol，同样内嵌 `dist/` 前端、可独立运行（但不会执行 beforeBuildCommand，嵌入的是上次 npm build 的 dist，可能略旧；正式发布仍走 `npm run tauri build`）。

#### Linux 构建（Ubuntu 22.04+/WSL2）

> 树莓派 4（aarch64）完整部署（交叉编译 + 内核驱动 + 实机验证）见 **[docs/deploy/raspberry-pi.md](docs/deploy/raspberry-pi.md)**，四步脚本在 `deploy/pi4/`。

```bash
# 系统依赖（一次）
sudo apt install build-essential pkg-config curl \
  libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev \
  librsvg2-dev libudev-dev libxdo-dev libssl-dev
curl https://sh.rustup.rs | sh                 # Rust 工具链
cd ch347-toolbox && npm ci && npm run build    # 前端（任意平台预生成亦可）
cd src-tauri && cargo build --release          # 产物 target/release/ch347-toolbox
```

运行前把 `resources/libch347.so` 复制到可执行文件旁（或设 `CH347_LIB_PATH` / 安装到系统库路径）。

**Linux 硬件访问差异**：

- 官方 Linux 库为 **fd 制**（`CH347OpenDevice("/dev/usb/ch34x_pis0")` 返回 fd），需先编译加载内核驱动（`Driver/CH341PAR_LINUX/` 内 `driver/ch34x_pis.c`：`make && sudo insmod ch34x_pis.ko`，建议配 udev 规则免 sudo）。WSL2 默认内核不含 USB 直通，实机操作需物理 Linux 主机，或自编译 WSL 内核 + usbipd-win。
- Linux 库无序列号/热插拔通知接口：设备以 `/dev` 节点路径为标识，插拔后需手动刷新列表。
- SWD 烧录依赖支持 CH347 的 OpenOCD：Windows 版已内置于 `resources/openocd/`；Linux 需自行编译（`CH347_OPENOCD_DIR` 指定根目录，内含 `bin/openocd` + `scripts/`）。
- 其余能力（I2C/SPI/GPIO/扩展板 EXIO/LCD/电源/串口/MCP 全部 41 个工具）跨平台一致。

### MCP 接入（Agent 操作实机）

1. 应用内"MCP"面板启动服务、按需轮换令牌；端口与令牌持久化在 `%APPDATA%\com.pomin.ch347-toolbox\mcp.json`（属用户环境，请勿外传）。
2. 客户端配置示例（以 Claude Code 为例，占位符替换为你自己的值）：

```json
{
  "mcpServers": {
    "usbtool": {
      "type": "http",
      "url": "http://127.0.0.1:<端口>/mcp",
      "headers": { "Authorization": "Bearer <令牌>" }
    }
  }
}
```

3. 也可用环境变量无头拉起：`CH347_MCP_AUTOSTART=1` + `CH347_MCP_PORT` / `CH347_MCP_TOKEN`。
4. Agent 操作前应遵循 [`CLAUDE.md`](CLAUDE.md) 的行为约束（设备生命周期、SWD 独占、安全红线：烧录/改地址须用户明示授权）。

### 典型用法示例

**读 I2C 传感器（AHT20，实测）**：`ch347_open` → `i2c_scan`（应答 0x38）→ 读 1 字节状态（bit3=已校准）→ 写 `AC 33 00` 触发测量 → 等 80ms → 读 7 字节，按 20bit 拆分：`湿度% = SRH/2^20×100`，`温度℃ = ST/2^20×200−50` → `ch347_close`。

**调试外部目标板**：确认 EXIO 固件运行（SWD 已对外）→ `swd_detect` 探测 → `swd_program` 烧录（外部目标 NRST 不接适配器时传 `reset_mode="none"`）；配合 `exio_out_reset_pulse`（按目标极性发复位脉冲）。

**板载固件一键更新**：`stm32_flash_onboard`（需用户授权）自动完成 进 Bootloader → 烧录 → 恢复运行 全流程，约 1.7s。

**LCD**：`lcd_fill` / `lcd_image` / `lcd_play_gif`（播放期间独占，可 `lcd_stop_play` 中止）。

**LCD 状态页（AI 接管提示）**：`lcd_show <名>` 按名显示全屏状态页——`connect`（接线引导，设备连接后自动显示）、`busy_flash`（正在烧录，板载/SWD 烧录自动切换）、`busy_debug`（正在调试，swd_detect 自动）、`busy_test`（闭环测试）。资源按名查找、路径不硬编码：替换 `%APPDATA%\com.pomin.ch347-toolbox\lcd\` 下的同名 PNG 即可自定义；源文件在 `ch347-toolbox/assets/lcd/`。

### 已知注意事项

- Windows 下 USB 偶发卡死/枚举消失（改板期尤其），重插即愈；软件层已做自动重连。
- 固件运行中 SWD 默认指向外部目标——想连板载须先进 Bootloader（这是特性不是 bug）。
- 低电平复位的目标板接 RST_O 时建议配置为开漏输出，推挽可能导致目标 SWD 烧录异常。
- 对外输出默认低电平：接低有效复位的目标板时，上电即处于复位态，用界面"释放"按钮或 `exio_out_reset_pulse` 释放。

## 文档索引

| 内容                                           | 位置                                                                                                       |
| ---------------------------------------------- | ---------------------------------------------------------------------------------------------------------- |
| 系统硬件框图 / 软件架构图 / 烧录流程图         | 本 README 内嵌 Mermaid（GitHub/网页原生渲染；本地 VS Code 预览需装 Markdown Preview Mermaid Support 扩展） |
| [Hardware/引脚定义.txt](Hardware/引脚定义.txt) | 排针引脚定义                                                                                               |
| [CLAUDE.md](CLAUDE.md)                         | Agent 实机操作约束                                                                                         |

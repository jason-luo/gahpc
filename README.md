# gahpc — 跨平台 AHP 代理客户端

**gahpc** 为 [ahpc-rs](https://github.com/jason-luo/ahpc-rs) Rust 代理引擎提供原生桌面外壳：macOS 是 SwiftUI 菜单栏应用，Windows 是低内存占用的原生托盘程序。两者共享同一个 Rust 核心（`ahpc-rs/`），通过 C FFI 调用。

![macOS](https://img.shields.io/badge/macOS-13.1%2B-brightgreen)
![Windows](https://img.shields.io/badge/Windows-10%2B-blue)
![Rust](https://img.shields.io/badge/Rust-1.70%2B-orange)

> 代理引擎本身：本地监听明文 TCP → RSA-OAEP 协商密钥 → AES-CFB/OFB/CTR 加密转发到 AHP 服务端。两个平台的外壳只负责配置、启停、状态展示和自启，不含代理协议逻辑。

---

## 功能

### 两个平台共有

- **系统托盘/菜单栏图标** — 运行中切换图标状态
- **快捷启停** — 从托盘菜单/菜单栏直接启动或停止代理
- **开机自启** — 登录后自动拉起程序
- **启动即连接** — 可配置应用启动时自动连接代理
- **Rust 核心** — 高性能异步 I/O，共享同一份 `ahpc-rs`
- **多种加密** — AES-128/192/256 CFB/OFB/CTR 共 9 种模式

### macOS 专属（`gahpc-macos/`）

- **图形化设置面板** — SwiftUI 配置代理服务器、加密参数、高级选项
- **诊断日志** — 应用内查看、复制运行日志
- **Keychain 保护** — Auth Key 存入系统钥匙串，配置中不留明文

### Windows 专属（`gahpc-windows/`）

- **原生 Win32 托盘** — 无 winit/muda 运行时，空闲私有提交内存约 7–10 MiB
- **右键菜单** — 状态、启停、打开配置、开机自启、退出
- **DPAPI 保护** — Auth Key 按用户账户加密存 `auth_key.bin`，`client.json` 不留明文
- **单实例** — 重复双击不会启动第二个进程
- **文件日志** — 轻量日志写入配置目录，256 KiB 轮转

---

## 项目结构

```
gahpc/
├── .github/workflows/ci.yml       # GitHub Actions（macOS 构建与测试）
├── .gitignore
├── .gitmodules                    # ahpc-rs submodule 配置
├── ahpc-rs/                       # Rust 代理核心（submodule，两个平台共享）
│   ├── src/
│   │   ├── lib.rs                 # C FFI 导出 (ahpc_start/stop/status)
│   │   ├── config.rs              # 配置解析与校验
│   │   ├── connection.rs          # TCP 监听与加密隧道
│   │   ├── crypto.rs              # AES/RSA/SHA 密码学实现
│   │   └── main.rs                # CLI 入口
│   └── Cargo.toml
├── gahpc-macos/                   # macOS 菜单栏应用
│   ├── gahpc/                     # SwiftUI 源码
│   │   ├── gahpcApp.swift         # App 入口、菜单栏、登录项
│   │   ├── ContentView.swift      # 设置面板 UI
│   │   ├── ConfigModel.swift      # 配置模型与持久化
│   │   ├── ProxyController.swift  # 代理状态与 FFI 调度
│   │   ├── RustBridge.swift       # Rust FFI 桥接
│   │   ├── gahpc-Bridging-Header.h
│   │   └── gahpc.entitlements     # Sandbox 权限
│   ├── gahpcTests/                # 单元测试
│   │   └── ConfigModelTests.swift
│   ├── gahpc.xcodeproj/           # Xcode 项目
│   └── scripts/
│       ├── build-rust.sh          # 构建 libahpc.a (x86_64-apple-darwin)
│       └── setup-xcode.rb         # Xcode 项目配置脚本
├── gahpc-windows/                 # Windows 托盘应用（独立 binary crate）
│   ├── Cargo.toml                 # path = "../ahpc-rs"
│   ├── src/
│   │   ├── main.rs                # 入口、参数解析、配置加载
│   │   ├── tray.rs                # Win32 托盘、消息循环、右键菜单
│   │   ├── bridge.rs              # FFI 封装
│   │   ├── config.rs              # 配置加载与校验
│   │   ├── secret.rs              # DPAPI 密钥保护
│   │   ├── autostart.rs           # HKCU Run 自启
│   │   └── app_log.rs             # 文件日志
│   ├── resources/                 # 托盘图标（.ico）、版本资源
│   ├── client.example.json        # 配置模板
│   ├── install-autostart.ps1
│   ├── uninstall-autostart.ps1
│   └── scripts/
│       ├── build-rust-windows.sh  # 从 macOS/Linux 交叉编译
│       └── build-rust-windows.ps1 # Windows 本机编译
├── build/                         # 构建产物（忽略）
├── LICENSE
└── README.md
```

### 数据流

```
浏览器/应用 ──plaintext──▶ gahpc 外壳 ──encrypted──▶ AHP 服务器
     ▲                                                │
     └────────────── plaintext ◀──────────────────────┘
```

---

## 通用前提

1. 初始化 submodule（两个平台都需要）：

```bash
git clone <仓库地址>
cd gahpc
git submodule update --init --recursive
```

2. 一个可用的 AHP 代理服务器，以及服务器提供的 RSA 公钥（PEM 格式）。

---

## macOS 构建与运行

### 环境

| 工具 | 版本要求 |
|---|---|
| macOS | 13.1+ (Ventura) |
| Xcode | 15.2+ |
| Rust | 1.70+ ([rustup](https://rustup.rs)) |
| 目标 | `x86_64-apple-darwin` |

```bash
rustup target add x86_64-apple-darwin
```

> 当前只构建 `x86_64`。Apple Silicon 机器需要 Rosetta；原生 arm64/Universal 构建暂未启用。

### 1. 编译 Rust 核心库

```bash
bash gahpc-macos/scripts/build-rust.sh
```

或手动：

```bash
cd ahpc-rs
cargo build --release --locked --target x86_64-apple-darwin
cp target/x86_64-apple-darwin/release/libahpc.a target/release/libahpc.a
```

### 2. 构建与打包

以下命令在仓库根目录执行。

```bash
export PATH="$HOME/.cargo/bin:/opt/homebrew/bin:/usr/local/bin:$PATH"

xcodebuild \
  -project gahpc-macos/gahpc.xcodeproj \
  -scheme gahpc \
  -configuration Release \
  -destination 'platform=macOS,arch=x86_64' \
  -derivedDataPath build/DerivedData \
  clean build \
  CODE_SIGNING_ALLOWED=NO \
  CODE_SIGNING_REQUIRED=NO

APP="build/DerivedData/Build/Products/Release/gahpc.app"

# ad-hoc 签名并保留 sandbox/网络权限
codesign --force --sign - \
  --entitlements gahpc-macos/gahpc/gahpc.entitlements \
  "$APP"

codesign --verify --deep --strict --verbose=2 "$APP"
```

安装到 `/Applications`（覆盖前先退出旧版本）：

```bash
rm -rf /Applications/gahpc.app
ditto "$APP" /Applications/gahpc.app
open /Applications/gahpc.app
```

生成可分发压缩包：

```bash
ditto -c -k --sequesterRsrc --keepParent "$APP" build/gahpc.zip
```

说明：

- 本项目是 ad-hoc 签名，不提供 Developer ID 签名或公证；跨机器分发可能触发 Gatekeeper。
- 测试登录项时请把 app 放到 `/Applications`；首次读取 Keychain 可能需要在系统弹窗中允许。
- ad-hoc 签名下 `spctl` 校验失败是正常现象，只要 `codesign --verify` 通过即可。

### Xcode GUI

打开 `gahpc-macos/gahpc.xcodeproj`，选择 **gahpc** target：

- **Debug 构建：** ⌘R 直接运行
- **Release 构建：** Product → Build，随后用 Product → Show Build Folder in Finder 查看 `gahpc.app`

> Xcode 的 "Build Rust Static Library" 脚本阶段会自动执行 `cargo build`；若报 `cargo: command not found`，确认脚本中 PATH 包含 `$HOME/.cargo/bin`（见 FAQ）。

### 测试

测试 target `gahpcTests` 直接编译 `ConfigModel.swift`，不依赖 Rust 静态库或 GUI：

```bash
xcodebuild \
  -project gahpc-macos/gahpc.xcodeproj \
  -scheme gahpcTests \
  -configuration Debug \
  -destination 'platform=macOS,arch=x86_64' \
  -derivedDataPath build/TestDerivedData \
  build CODE_SIGNING_ALLOWED=NO

xcrun xctest build/TestDerivedData/Build/Products/Debug/gahpcTests.xctest
```

---

## Windows 构建与运行

Windows 外壳是独立 Rust 二进制 crate，用 `path = "../ahpc-rs"` 共享同一份核心，不污染 submodule。产物是单一 exe（GUI 子系统，无控制台窗口），约 1.8 MiB。

### 方式一：Windows 本机编译（推荐，MSVC）

前置条件：

1. Rust（rustup），host 选 `x86_64-pc-windows-msvc`
2. Visual Studio Build Tools，勾选 **"Desktop development with C++"**（提供 `link.exe` 和 Windows SDK 的 `rc.exe`）

```powershell
powershell -ExecutionPolicy Bypass -File gahpc-windows\scripts\build-rust-windows.ps1
```

脚本自动：安装缺失的 target → 找 SDK 里最新的 `rc.exe` 编译版本资源 → `cargo build --release` → 把 exe、自启脚本、配置模板拷到 `build\windows\`。

找不到 `rc.exe` 时只警告跳过版本资源，托盘图标仍嵌入，功能不受影响。

若装的是 GNU 工具链（mingw-w64）：

```powershell
powershell -ExecutionPolicy Bypass -File gahpc-windows\scripts\build-rust-windows.ps1 -Target x86_64-pc-windows-gnu
```

### 方式二：从 macOS/Linux 交叉编译

需要 zig（或 mingw-w64）作为链接器。脚本会自动在 `~/.local/zig-*/zig` 中查找 zig，无需手动配 PATH。

```bash
bash gahpc-windows/scripts/build-rust-windows.sh
```

产物同样在 `build/windows/`。支持传目标参数：`x86_64-pc-windows-gnu`（默认）或 `aarch64-pc-windows-gnu`。

### 产物与部署

`build/windows/` 包含：

- `gahpc-windows.exe`
- `client.example.json` — 复制为 `client.json` 后填写
- `install-autostart.ps1` / `uninstall-autostart.ps1`

**配置位置**（优先级从高到低）：

1. `--config <路径>` 显式指定
2. 便携模式：exe 同目录的 `client.json`
3. `%APPDATA%\ahpc\client.json`

**Auth Key** 由 DPAPI 加密存为同目录的 `auth_key.bin`。若旧 `client.json` 里还有明文 `auth_key`，首次启动会迁移到 `auth_key.bin` 并从 JSON 中抹除。日志写在配置目录的 `gahpc-windows.log`。

### 命令行参数

GUI 子系统不创建控制台，因此这些命令"看起来没反应"但实际已生效：

```cmd
gahpc-windows.exe --install-autostart      :: 注册开机自启
gahpc-windows.exe --uninstall-autostart    :: 取消开机自启
gahpc-windows.exe --config D:\path\client.json
```

配置模板字段说明见 `gahpc-windows/client.example.json`。`cipher` 默认 `aes-256-ctr`（注意核心 CLI 默认是 `aes-256-cfb`，两者不同）；`auto_start` 默认 `false`，改成 `true` 则登录即连接。

### 状态口径

托盘图标只反映**引擎是否运行**（`ahpc_status()`：监听端口是否绑定成功），与 macOS 菜单一致。它**不**表示到 AHP 服务端的真实连通性——核心采用按需连接，没有常驻上游会话。

---

## 使用说明

### macOS

1. 点击菜单栏图标 → **设置**，填写代理服务器、RSA 公钥、加密算法、本地绑定（默认 `127.0.0.1:8089`）。
2. 点击 **启动** 或菜单栏 **启动代理 / 停止代理**。
3. 菜单栏 **查看日志** 打开诊断窗口。
4. 开启 **应用启动时自动运行**，下次启动自动连接。

### Windows

1. 把 `client.example.json` 复制为 `client.json`，填写代理服务器、RSA 公钥等。
2. 双击 `gahpc-windows.exe`，托盘出现图标；右键菜单可启停、打开配置、切换自启、退出。
3. 启用自启（三选一）：右键菜单点 **开机自启**；运行 `install-autostart.ps1`；或 `gahpc-windows.exe --install-autostart`。
4. 若需登录即连接，把 `client.json` 的 `auto_start` 改为 `true`。

### 配置浏览器

两个平台都把本地代理指向 `127.0.0.1:8089`（或自定义端口），即可通过加密隧道访问网络。

---

## 分发方式

本项目按 **自用 + 源码分发** 配置：

- macOS：ad-hoc 签名，不做公证；复制到其他 Mac 可能被 Gatekeeper 拦截，需手动允许。当前只支持 `x86_64`。
- Windows：提供单一 exe + 配置模板 + 自启脚本，无需安装运行时；自启写 HKCU `Run`，不需要管理员权限。
- 源码分发时，接收方需自行构建（Windows 还需 VS Build Tools 或 zig）。

---

## 常见问题

### `cargo: command not found`（macOS）

Xcode 构建脚本环境没有 Rust bin 路径：

```bash
echo 'export PATH="$HOME/.cargo/bin:$PATH"' >> ~/.zshrc
```

### macOS `Operation not permitted` 无法监听端口

Sandbox 权限不足，`gahpc-macos/gahpc/gahpc.entitlements` 已包含：

```xml
<key>com.apple.security.network.server</key>  <!-- 监听端口 -->
<key>com.apple.security.network.client</key>  <!-- 出站连接 -->
```

### Auth Key 存在哪里？

- **macOS**：Keychain，service `xyz.luoxy.gahpc`，account `auth_key`；`UserDefaults` 的 `proxy_config` 不再存明文。ad-hoc 重签后可能再次弹授权，点"始终允许"即可。
- **Windows**：配置目录的 `auth_key.bin`，DPAPI 按用户账户加密；`client.json` 不留明文。该文件换 Windows 账户后无法解密，需重新填写 Auth Key。

### macOS 登录时自动启动失败

1. app 已放到 `/Applications`。
2. 系统设置 → 通用 → 登录项中允许该 app。
3. ad-hoc 签名下 `SMAppService` 可能被 macOS 拒绝，这是签名限制，不代表配置错误。

### Windows 托盘图标没出现 / 菜单点了没反应

先看配置目录的 `gahpc-windows.log`：

- 图标创建失败会记录 `CreateIconFromResourceEx` 相关错误。
- 菜单点击无响应旧版本曾因同线程锁死锁，当前版本已用 `TPM_RETURNCMD` 修复；若仍复现请附日志。

### Windows `LNK1123` / `CVT1100: duplicate resource`

构建脚本在同一 shell 重复运行时曾把 `version.res` 重复传给链接器，现已去重。保险起见可先清理再跑：

```powershell
$env:CARGO_ENCODED_RUSTFLAGS = $null
powershell -ExecutionPolicy Bypass -File gahpc-windows\scripts\build-rust-windows.ps1
```

### macOS 提示"无法验证开发者"

压缩/网络传输后可能带 quarantine 标记，确认来源可信后：

```bash
xattr -dr com.apple.quarantine /Applications/gahpc.app
```

### `.app` 体积异常大（800MB+）

检查是否将 `ahpc-rs/target/` 打包进了 Resources。正确的 `.app` 应在 **5MB 左右**。

---

## 许可证

[MIT](LICENSE)

---

## 致谢

- [ahpc-rs](https://github.com/jason-luo/ahpc-rs) — Rust 代理核心引擎
- [azure-http-proxy](https://github.com/lxrite/azure-http-proxy) — AHP 协议参考实现

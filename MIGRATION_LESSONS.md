# Copy++ 从 C# WPF 迁移到 Rust 原生 Win32 经验教训

本文档固化了在 `rust-rewrite` 分支将 Copy++（.NET Framework 4.6.1 / WPF）重写为 Rust + 原生 Win32 应用（`windows-sys`）过程中的关键决策、踩坑记录与验证清单，供后续维护与其他小工具迁移参考。

## 1. 架构与选型

- **极低内存目标优先选原生 Win32 (`windows-sys`)**：
  - 避免 Tauri/WebView2（常驻内存 50–150 MB+），也避免引入 `tokio` / `reqwest` 等重型异步运行时。
  - 使用 `windows-sys`（零 COM 宏膨胀、编译快）+ `ureq`（同步 HTTP，在 `std::thread` 后台线程执行）+ `rustls`（无 OpenSSL C 依赖），最终 Release 产物仅 **1.7 MB**，无额外运行时依赖。
- **核心逻辑与平台层解耦**：
  - 将 `config.rs`、`text.rs`、`translate.rs` 与 `win32/` 分离，使核心业务逻辑可以在 Linux 主机上直接通过 `cargo test` 验证。
  - 为避免 Linux 上 `cargo test` 报 Windows 调用方缺失导致的 `dead_code` 警告，在 `src/main.rs` 中对这两个模块使用 `#[cfg_attr(not(windows), allow(dead_code))]`，同时保留 Windows 目标下的严格警告检查。
- **修复原版算法与阻塞问题**：
  - 原版 C# 在循环中反复调用 `String.Remove` / `Insert` + `Regex.IsMatch`（接近 $O(n^2)$），迁移时改为单遍扫描 + `String::with_capacity`（$O(n)$），并复用统一的 `process_text` 供自动/手动模式共用。
  - 原版在 UI 线程同步等待 HTTP 请求，迁移时改为 `thread::spawn` + `PostMessageW(WM_APP_TRANS_DONE)` 回传结果，避免界面卡死。
- **提前审计缺失依赖**：
  - 迁移前发现原 `.csproj` 引用的 `API.cs` 与 `GoogleTranslateFreeApi` 不在仓库中，因此改为百度翻译由用户自配 AppID/SecretKey、谷歌翻译走公开 `translate_a/single` 接口、DeepL 保留浏览器跳转。

- **Visual Studio 默认 `.gitignore` 陷阱**：
  - 原 C# 仓库的 `.gitignore` 包含 `[Ww][Ii][Nn]32/`，会导致 `git add src/` **静默忽略** `src/win32/` 源码目录。需在 `.gitignore` 末尾追加 `!src/win32/` 并用 `git show --stat` 核对提交文件清单。

## 2. Linux → Windows GNU 交叉编译

- **工具链配置**：
  - Linux 端安装 `gcc-mingw-w64-x86-64`、`binutils-mingw-w64-x86-64`，执行 `rustup target add x86_64-pc-windows-gnu`。
  - 在 `.cargo/config.toml` 中设置 `linker = "x86_64-w64-mingw32-gcc"` 与 `rustflags = ["-C", "link-arg=-mwindows"]`（配合 `#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]` 隐藏控制台窗口）。
- **Release 体积优化**：
  - `[profile.release]` 使用 `opt-level = "z"`, `lto = true`, `codegen-units = 1`, `strip = true`, `panic = "abort"`。
- **嵌入图标与 Manifest（`.rsrc`）的坑**：
  - 在 `build.rs` 中调用 `x86_64-w64-mingw32-windres -I assets --target=pe-x86-64 -O coff -i assets/app.rc -o <OUT_DIR>/app_res.o`。
  - **必须**用 `cargo:rustc-link-arg=<OUT_DIR>/app_res.o` 直接链接 `.o` 文件，而**不要**打包进 `.a` 静态库，否则 `ld` 会裁剪掉未被引用的 `.rsrc` 节。
  - 记得在 `build.rs` 顶部按 `CARGO_CFG_TARGET_OS == "windows"` 保护，避免影响 Linux `cargo test`。

## 3. `windows-sys 0.59` 常见坑

- **常量/函数模块归属变化**（升级版本时建议先用 `rg` 查 crate 源码）：
  - `HWND`、`GlobalFree` 位于 `Win32::Foundation`。
  - `GetClientRect` 位于 `Win32::UI::WindowsAndMessaging`（不在 `Graphics::Gdi`）。
  - `SS_LEFT` 在 `windows-sys 0.59` 的 `WindowsAndMessaging` 中未导出（值为 `0u32`）。
  - `SetWindowSubclass` / `DefSubclassProc` 位于 `Win32::UI::Shell`。
  - `DwmSetWindowAttribute` 需在 `Cargo.toml` 显式开启 `Win32_Graphics_Dwm` feature。
- **消息常量匹配遗漏**：
  - `match msg { WM_APP_DOUBLE_COPY => ... }` 若忘记 `use hook::WM_APP_DOUBLE_COPY;`，Rust 会把它当成通配变量绑定，吞掉后续所有分支（好在编译器会报 `unreachable pattern` 警告，必须零警告编译）。
- **`thread_local!` 中的 `Cell<bool>`**：
  - 传给函数 `&Cell<bool>` 时不能写 `&MY_FLAG`，需通过 `MY_FLAG.with(|c| ...)` 访问。

## 4. 原生 Win32 美化（Fluent Light）经验

- **现代控件外观必备项**：
  - 仅靠调用 Win32 API 不够，必须在 `assets/app.manifest` 中声明 `Microsoft.Windows.Common-Controls 6.0.0.0` 和 `PerMonitorV2` DPI 感知，并在启动时调用 `InitCommonControlsEx`。
  - 使用 `DwmSetWindowAttribute` 设置 `DWMWA_CAPTION_COLOR`、`DWMWA_TEXT_COLOR` 与 `DWMWCP_ROUND` 适配 Win11 标题栏与圆角（Win10 自动忽略返回值）。
- **彻底告别 Win95 灰底块**：
  - 静态文本直接绘制在双缓冲画布上，避免 `STATIC` 控件出现灰底或文字截断。
  - 弹窗与对话框统一返回 `WM_ERASEBKGND => 1`，在 `WM_PAINT` 中用解析 SDF 抗锯齿 `Canvas` + `CreateDIBSection`（`biHeight = -(h as i32)` top-down 32bpp）+ `BitBlt` 一次性绘制，无闪烁。
  - 对只读 `EDIT` 控件和 `COMBOBOX` 列表，需正确处理 `WM_CTLCOLORSTATIC` / `WM_CTLCOLOREDIT` / `WM_CTLCOLORLISTBOX`。
- **字节序区分**：
  - Win32 `COLORREF` 是 `0x00BBGGRR`，而 32bpp `DIB` 像素是 `[B, G, R, A]`（小端 `u32` 为 `0xAARRGGBB`）。用独立的 `Rgb::to_colorref()` 与 `Rgb::to_bgra()` 封装并加单元测试避免颜色写反。
- **自绘按钮与开关注意事项**：
  - 对 `BS_OWNERDRAW` 按钮**不要**使用 `BM_GETCHECK` / `BM_SETCHECK`，应在 Rust 状态中维护布尔值并调用 `InvalidateRect` 触发重绘。
  - 通过 `SetWindowSubclass` 监听 `WM_MOUSEMOVE` + `TrackMouseEvent(TME_LEAVE)` + `WM_SETCURSOR(IDC_HAND)` 提供悬停与手型光标反馈。
  - 弹窗内的只读 `EDIT` 控件需单独子类化拦截 `VK_ESCAPE`，否则焦点在文本框内按 `Esc` 无法关闭弹窗。
- **资源释放**：
  - 每次 `SelectObject` 选入新 GDI 对象后，在 `DeleteObject` 前必须先选回旧对象；窗口销毁时释放自建的 `HFONT` 与 `HBRUSH`，并卸载键盘钩子与托盘图标。

## 5. 图标与构建后校验清单

- **图标制作**：用 4x 超采样（1024×1024）绘制后 LANCZOS 下采样，导出包含 `16 / 24 / 32 / 48 / 64 / 128 / 256` 的多尺寸 PNG 压缩 `assets/icon.ico`，并在浅色/深色背景上检查 16×16 托盘可读性。
- **无 Windows 桌面环境下的校验**：
  1. `cargo test`：全通过、0 warnings。
  2. `cargo build --release --target x86_64-pc-windows-gnu`：0 errors、0 warnings。
  3. 用 `file` 与 `x86_64-w64-mingw32-objdump -h` 确认产物为 `PE32+ executable (GUI) x86-64` 且存在 `.rsrc` 节。
  4. 解析 PE `.rsrc` 根目录确认包含 `RT_ICON`、`RT_GROUP_ICON` 与 `RT_MANIFEST`，并检索确认包含 `Microsoft.Windows.Common-Controls`、`6.0.0.0` 与 `PerMonitorV2`。

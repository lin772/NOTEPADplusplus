# Notepad++ - 现代笔记编辑器

一款使用 Tauri + Vue3 构建的高性能笔记编辑器，具有精美的 UI 和丰富的功能。

![版本](https://img.shields.io/badge/版本-0.1.0-blue)
![平台](https://img.shields.io/badge/平台-Windows%20%7C%20macOS%20%7C%20Linux-lightgrey)
![技术栈](https://img.shields.io/badge/技术栈-Tauri%20%2B%20Vue3-green)

## ✨ 功能特性

### 核心功能
- 📁 **笔记本管理** - 创建、删除、重命名笔记本
- 📝 **笔记管理** - 创建、编辑、删除笔记
- 💾 **自动保存** - 支持 Ctrl+S 快捷键保存
- 🔍 **全文搜索** - 快速搜索笔记内容
- 📂 **打开外部文件** - 支持打开 .txt 文件

### 编辑器高级功能
- 🎯 **关键字高亮** - TODO/FIXME/NOTE/HACK/BUG/OPTIMIZE 彩色高亮
- 🔎 **搜索替换** - 支持 Ctrl+F 搜索，Ctrl+H 替换
- 🎨 **格式化** - JSON 格式化/压缩，文本缩进格式化
- 📊 **行号显示** - 清晰的行号指示
- ⚡ **大文件优化** - 虚拟滚动支持，流畅编辑大文件

### UI 特性
- 🌓 **深色/浅色主题** - 一键切换，支持系统主题跟随
- ✨ **精致动画** - 平滑过渡效果， Hover 动画
- 🎨 **现代化设计** - 专业级 UI 设计
- 📱 **响应式布局** - 适配不同屏幕尺寸

### 快捷键
| 快捷键 | 功能 |
|--------|------|
| `Ctrl+S` | 保存 |
| `Ctrl+F` | 搜索 |
| `Ctrl+H` | 替换 |
| `Ctrl+Z` | 撤销 |
| `Ctrl+Shift+Z` | 重做 |
| `Tab` | 插入缩进 |

## 📦 安装

### Windows（NSIS 本地安装包）
1. 构建后在 `src-tauri/target/release/bundle/nsis/` 找到 **`Notepad++_*_x64-setup.exe`**
2. 该安装包已配置为 **嵌入 WebView2 离线运行时**（安装目标机**不必再联网**装 WebView2；安装包体积会增大约 **120MB+**）
3. 安装向导支持 **简体中文 / English**，默认安装到当前用户目录（无需管理员）

### 免安装版本
构建后使用 `src-tauri/target/release/notepad-plus-plus.exe`；若只要 exe、跳过安装包下载，可执行 `npm run tauri:build:exe` 或双击 `build-exe-only.bat`

## 日常开发（改 Bug 不要重装安装包）

- **请用开发模式**：终端执行 `npm run tauri:dev`，或 Windows 下双击根目录 **`dev.bat`**。
- 前端 `src/` 保存后由 Vite **热更新**；改了 `src-tauri/` 里 Rust 会 **自动重新编译** 再拉起窗口。
- **只有**要发给别人或做安装测试时，才需要 `npm run tauri:build` / `build-release.bat`（会打 NSIS 安装包）。不要每次修小问题都走完整安装包流程。

在 Cursor / VS Code：**终端 → 运行任务 → `Tauri: Dev (hot reload, no installer)`**（已写在 `.vscode/tasks.json`）。

## 🚀 从源码构建

### 环境要求
- [Node.js](https://nodejs.org/) (v18 或更高)
- [Rust](https://rustup.rs/) (最新稳定版)
- Windows: [Microsoft C++ 生成工具](https://visualstudio.microsoft.com/visual-cpp-build-tools/)

### 构建步骤

```bash
# 1. 克隆仓库
git clone <repository-url>
cd NOTEPAD++

# 2. 安装依赖
npm install

# 3. 开发模式运行（需已安装 Rust，并执行过 rustup default stable）
npm run tauri:dev

# 4. 构建发布版本（含 NSIS 安装包）
npm run tauri:build

# 可选：仅编译 exe，不下载 NSIS/WiX 等打包工具（更快）
npm run tauri:build:exe
```

### Windows 脚本说明
| 脚本 | 用途 |
|------|------|
| **`dev.bat`** | **日常改 Bug / 写功能**：等价 `npm run tauri:dev`，无需重装 |
| `build-release.bat` | 正式发布：前端 + NSIS 安装包（慢，仅分发时用） |
| `build-exe-only.bat` | 只要 `release` 目录下的 exe，不打安装包 |
| `stop-cargo-lock.bat` | 结束卡住的 `cargo.exe` |

## 🏗️ 项目结构

```
NOTEPAD++/
├── dev.bat                 # 日常开发入口（推荐）
├── build-*.bat             # 发布 / 打包用
├── .vscode/
│   ├── tasks.json          # 运行任务：Tauri Dev、仅编 exe
│   └── settings.json
├── src/                    # 前端（Vue3 + Vite）
│   ├── assets/
│   ├── components/         # Sidebar.vue, Editor.vue
│   ├── store/              # invoke 与状态
│   ├── utils/
│   └── App.vue
├── src-tauri/              # Tauri 2 + Rust
│   ├── capabilities/       # 权限
│   ├── icons/
│   ├── src/main.rs
│   ├── Cargo.toml
│   └── tauri.conf.json
├── .cargo/config.toml      # crates 镜像（可选）
├── .npmrc                  # npm 镜像（可选）
├── package.json
├── README.md
└── 手动构建步骤.txt
```

## 🛠️ 技术栈

- **前端框架**: Vue 3 + TypeScript
- **桌面框架**: Tauri 2.0
- **构建工具**: Vite
- **样式**: CSS3 + CSS Variables
- **后端**: Rust

## 📝 使用说明

### 创建笔记本
1. 点击左侧边栏顶部的「➕」按钮
2. 输入笔记本名称
3. 确认创建

### 创建笔记
1. 点击「新建」按钮
2. 选择要创建的笔记本
3. 输入笔记名称
4. 开始编辑

### 搜索和替换
- 按 `Ctrl+F` 打开搜索面板
- 按 `Ctrl+H` 打开替换面板
- 支持区分大小写搜索

### 格式化
1. 点击工具栏的「≡」按钮
2. 选择格式化选项：
   - ✨ 格式化 JSON
   - 📦 压缩 JSON
   - 📐 格式化缩进

## ⚙️ 配置

### 主题设置
- 点击顶部标题栏的「深色模式/浅色模式」按钮切换
- 或点击侧边栏顶部的 ☀️/🌙 图标

## 🐛 已知问题

1. 首次启动可能需要几秒钟加载时间
2. 超大文件（>10MB）可能需要更长时间打开

## 📄 许可证

MIT License

## 🤝 贡献

欢迎提交 Issue 和 Pull Request！

## 📮 反馈

如有问题或建议，请通过以下方式联系：
- 提交 GitHub Issue
- 发送邮件到 <your-email>

---

Made with ❤️ using Tauri + Vue3

---
name: notepad++
description: 本地桌面笔记工具 - 融合印象笔记（树状管理）与 Notepad++（高效编辑）
---

## 一、项目框架

纯本地桌面笔记工具，轻量架构+高性能，不依赖数据库、不联网，打包为 Windows 可安装包。

- **桌面端**: Tauri（轻量启动、低内存、Windows 适配）
- **前端**: Vue3 + TypeScript（界面渲染、交互逻辑）
- **后端**: Rust（本地文件操作、高性能增删改查）
- **样式**: CSS（印象笔记级 UI、深色/浅色双主题）

## 二、项目结构

```
NOTEPAD++/
├─ .trae/                 # Trae 配置
│   ├─ skill.md           # 技能配置
│   └─ prompt.md          # 项目需求
├─ src/                   # Vue3 前端
│   ├─ components/        # 组件
│   │   ├─ Sidebar.vue    # 左侧笔记本/笔记树
│   │   ├─ Editor.vue     # 右侧文本编辑器
│   │   ├─ MenuBar.vue    # 顶部菜单栏
│   │   └─ StatusBar.vue  # 底部状态栏
│   ├─ store/             # 状态管理
│   ├─ types/             # TypeScript 类型
│   ├─ utils/             # 工具函数
│   ├─ App.vue            # 主界面
│   ├─ main.ts            # 入口
│   └─ env.d.ts           # 类型声明
├─ src-tauri/             # Tauri + Rust 后端
│   ├─ src/
│   │   ├─ main.rs        # 主程序
│   │   └─ commands.rs    # 文件操作命令
│   ├─ Cargo.toml
│   ├─ tauri.conf.json
│   └─ build.rs
└─ [配置文件...]
```

**存储模式**: 纯本地文件，笔记本=文件夹，笔记=.txt 文件，默认路径 `~/Documents/MyLocalNotes`

## 三、开发规则

1. **技术栈**: 严格遵循 Tauri+Vue3+Rust，禁止 Python/数据库/云端服务
2. **UI**: 对标印象笔记风格，深色/浅色双主题，圆角+阴影+过渡动画
3. **性能**: 启动<0.5s，空闲内存<80MB，10万行文本无卡顿
4. **代码**: 简洁易懂、注释清晰、命名规范，每步验证后再继续
5. **功能**: 聚焦本地笔记核心，不添加冗余功能

## 四、核心功能

- 树状笔记本/笔记管理（印象笔记风格）
- 高效文本编辑（Notepad++ 风格）
- 本地文件读写（Rust 后端）
- 深色/浅色主题切换
- 关键词高亮、搜索替换

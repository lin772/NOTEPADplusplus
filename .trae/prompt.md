# Notepad++ 桌面文本编辑器

## 项目概述
基于 Vue3 + Tauri 构建的跨平台文本编辑器，支持 Windows/macOS/Linux。

## 核心需求
1. **基础编辑**: 新建、打开、保存、另存为文件
2. **标签管理**: 多文档标签页，支持切换/关闭
3. **文本操作**: 查找、替换、跳转行号
4. **编码支持**: UTF-8、GBK、ASCII 等
5. **界面**: 简洁的编辑器界面，菜单栏、状态栏

## 技术约束
- Vue3 Composition API
- Tauri 2.x
- Rust 后端处理文件 IO
- 不使用外部编辑器组件，自行实现编辑区

## 目录结构
```
NOTEPAD++/
├─ .trae/           # Trae 配置
├─ src/             # Vue3 前端
│  ├─ components/   # 组件
│  ├─ views/        # 页面
│  └─ assets/       # 资源
└─ src-tauri/       # Tauri + Rust
   └─ src/          # Rust 源码
```

# 纸鸢 (Paperkite)

自用面向长篇小说创作的 **Windows + Android** 离线优先跨端写作工作台。

## 主要特性

- **离线纯文本存储**：章节正文保持独立 `.txt` 与结构化 JSON，支持原子存盘、自动历史快照与回收站。
- **设定词库自动高亮**：正文与大纲实时识别设定主名称及别名，支持悬浮/抽屉速查、出场章节反查与纯净模式切换。
- **单书工作流**：每部作品独立管理分卷章节、多份总纲/卷纲/章纲、标签分组设定集与书内笔记。
- **增量 WebDAV 同步**：BYOS 自带存储，基于清单增量同步，支持冲突副本保留与双端 Diff 合并；凭证由系统安全存储隔离保护。
- **双端交互适配**：Windows 多标签写作工作台与 Android 移动端专属界面（手势抽屉、软键盘标点栏、本地原生物理返回）。

## 技术栈

- **框架**：Tauri v2
- **前端**：Vue 3 · TypeScript · Pinia · CodeMirror 6
- **后端**：Rust

## 本地开发

```bash
npm install
npm run tauri:dev        # 桌面端开发预览
npm test                 # 运行前端单元测试
npm run tauri:build:win  # 构建 Windows 安装包
```

## License

[MIT](LICENSE)

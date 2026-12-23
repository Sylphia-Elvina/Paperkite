# 纸鸢 (Paperkite)

自用面向长篇小说创作的 **Windows + Android** 离线优先跨端写作工作台。

## 主要特性

- **离线纯文本存储与防丢稿**：章节正文保持独立 `.txt` 与结构化 JSON，支持原子存盘、全文档（章节/大纲/笔记）双配额 gzip 历史快照、可配置保留天数的软删除回收站与防膨胀滚动日志。
- **纯净写作与隐私保护**：内置三主题排版、离线霞鹜文楷、真实全角缩进与一键排版；正文与大纲实时识别设定主名称及别名（悬浮/抽屉速查、出场章节反查），支持纯净模式与双端可调淡色/模糊隐私模式。
- **单书工作流与批量管理**：每部作品独立管理分卷章节、多份总纲/卷纲/章纲、标签分组设定集与书内笔记；支持全库/书内多命中查找与按文档勾选批量替换，以及四类列表双端对称批量选择与排序模式。
- **全站导入导出与便携书包**：支持普通 TXT/MD 分章导入导出、设定/大纲/笔记结构化无损往返导入导出与 `.zip` 便携书包迁入迁出，Windows 与 Android 双端均支持原生自选保存路径。
- **增量 WebDAV 同步与双端适配**：BYOS 自带存储，基于清单与本地基线执行增量同步与三路合并，冲突副本永不静默覆盖并支持双端 Diff 合并；支持应用内检查更新，凭证由系统安全存储隔离保护。

## 技术栈

- **框架**：Tauri v2
- **前端**：Vue 3 · TypeScript · Pinia · CodeMirror 6
- **后端**：Rust

## 本地开发

```bash
npm install
npm run tauri:dev                                      # 桌面端开发预览
npm run typecheck                                      # TypeScript / Vue 类型检查
npm test                                               # 运行前端单元测试（Windows PowerShell: $env:CI=''; npm test）
npm run build                                          # 前端生产构建校验
cargo test --lib --manifest-path src-tauri/Cargo.toml  # 运行 Rust 核心单元测试
```

> 双端正式安装包（Windows NSIS 与 Android APK）由 GitHub Actions（`.github/workflows/release.yml`）在推送版本标签后云端自动构建并发布。

## License

[MIT](LICENSE)

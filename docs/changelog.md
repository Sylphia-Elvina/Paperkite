# 变更与决策记录 (Changelog)

> 按时间倒序记录现行版本的重要功能实现、架构调整、接口演进与废弃原因。  
> **历史归档**：[项目启动至 v1.0.1（2026-12-20 ~ 2026-12-21）](archive/changelog-v1.0.md)

---

## 2026-12-21 — v1.1.0：双端体验修复、应用内自动更新、运行日志与全局悬停提示

### 缺陷修复
- **全局结构化错误渲染修复**（`src/utils/error.ts`, `src/utils/error.test.ts` 及全站 18 处调用点）：统一 `formatErrorMessage` 提取 Rust `{ code, message }`、`Error`、嵌套 `cause` 与普通对象，消除 `[object Object]` 报错。
- **移动端弹窗安全区与「导入与导出」拆分**（`TransferModal.vue`, `TrashModal.vue`, `SnapshotModal.vue`, `ConflictMergeModal.vue`）：补齐顶部/底部 `safe-area-inset` 适配；移除 `TransferModal` 的单章复制页签，仅保留「导出 TXT / MD」与「导入稿件」。
- **移动端目录拖拽与触控交互修复**（`CatalogSidebar.vue`, `useCatalogDrag.ts`, `Entity/Note/OutlineListSidebar.vue`, `base.css`, `MobileChapterEditorView.vue`）：移动端禁用长按触发右键菜单、拦截拖拽期滚动穿透；关闭触控蓝框高亮；统一左抽屉章纲标题为「章纲 · 章节名」。
- **桌面端图标悬停提示稳定化与关闭按钮 `title` 补齐**（`AppTooltip.vue`, `tooltipPosition.ts`, `tooltipPosition.test.ts`, `tokens.css`, `App.vue` 及 10 个弹窗组件）：新增全局轻量自定义 Tooltip 浮层（绕开 Windows WebView2 无边框窗口下原生 `title` 偶发不弹出、点击切换状态后不刷新及禁用按钮无提示问题；支持三主题、智能视口避让、连续浏览加速与移动端自动跳过），并补齐 12 处关闭按钮 `title="关闭"`。

### 新增与优化
- **Windows 无缝覆盖更新与应用内一键下载安装**（`installer.nsi`, `update.rs`, `commands/mod.rs`, `SettingsMePanel.vue`, `.github/workflows/release.yml`）：移除 NSIS 卸载提示页自动覆盖原安装路径；新增 `download_and_install_update` 流式校验下载并推送进度、自动拉起无感覆盖重启；Android CI 校验递增 `versionCode`。
- **书架菜单统一、安卓书籍页瘦身与移动端目录菜单化**（`contextMenu.ts`, `AppContextMenu.vue`, `BookshelfPanel.vue`, `MobileBookHubView.vue`, `CatalogSidebar.vue`）：浮层菜单支持锚点定位；统一书架右键与 `⋯` 菜单；移除安卓书籍页无用状态标签；移动端目录头部保留「新建章节」，其余收拢至图标+文字菜单。
- **章纲更名、置顶切换、标题随正文滚动与右侧栏精简**（`ui.ts`, `novelLayout.ts`, `NovelEditor.vue`, `DesktopBookWorkspace.vue`, `MobileChapterEditorView.vue`, `RightAssistPanel.vue`, `MobileBottomSheet.vue`）：双端正文统一为纵向滚动流，标题随正文滚动；「本章剧情」更名为「章纲」，常用功能「章纲」激活态显示/关闭态隐藏，新增图钉按钮持久化切换 `plotCardPinned`（`PinOff` / `Pin` + `sticky` 吸附）；移除桌面右侧栏底部冗余收起按钮。
- **双端防膨胀运行日志系统与根目录调试脚本**（`logging.rs`, `error.rs`, `commands/mod.rs`, `lib.rs`, `logger.ts`, `main.ts`, `workspace.ts`, `SettingsMePanel.vue`, `dev.bat`）：独立轮转日志 `<appDataDir>/logs/paperkite.log*`（单文件 `1 MiB` × 4 份硬上限 `4 MiB`、单条截断 + 10 秒重复抑制、不参与同步），自动记录 Panic、IPC 错误与前端异常；新增 4 个日志 IPC（累计 66 个命令）并在「我的 → 设置 → 本地存储」提供查看与清理入口；新增根目录 `dev.bat`。
- **快捷标点拖拽排序、新建书籍空总纲与回收站自动清理**（`chipReorder.ts`, `MobilePunctuationBar.vue`, `storage/workspace.rs`, `storage/trash.rs`, `TrashModal.vue`）：快捷标点支持长按拖动排序；新建书籍默认空总纲；新增 `.paperkite/trash-config.json` 与 `get_trash_config` / `set_trash_config`，支持 7/15/30/90 天或永不自动清理（默认 30 天）。

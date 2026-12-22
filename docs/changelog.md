# 变更与决策记录 (Changelog)

> 按时间倒序记录现行版本的重要功能实现、架构调整、接口演进与废弃原因。  
> **历史归档**：[项目启动至 v1.0.1（2026-12-20 ~ 2026-12-21）](archive/changelog-v1.0.md)

---

## 2026-12-22 — v1.1.1：资料体系交互升级、长按排序联动与 Windows 升级确认页

### 缺陷修复
- **修复移动端大纲/设定/笔记返回重置标签状态**（`src/stores/ui.ts`, `OutlineListSidebar.vue`, `EntityListSidebar.vue`, `NoteListSidebar.vue`）：将各书的大纲子标签、章纲分卷折叠态、设定与笔记标签分组及搜索筛选词提升至 Pinia `ui` Store 持久化，解决移动端页面栈跳转返回或切栏后组件重建导致固定重置回总纲/全部的问题。
- **修复新建章节默认未选中最新分卷**（`CreateItemModal.vue`）：修正 `defaultVolumeId` 默认值覆盖 `undefined` 的问题，使未指定分卷时准确默认选中最新（最后）一卷，并将原生 `<select>` 替换为通用自定义下拉组件 `AppSelect.vue`，消除安卓原生选择器视图。

### 新增与优化
- **设定、大纲、笔记长按排序与目录联动**（`models/entity.rs`, `models/note.rs`, `storage/{entity,note,outline}.rs`, `commands/mod.rs`, `lib.rs`, `listReorder.ts`, `useListDragReorder.ts`, `Outline/Entity/NoteListSidebar.vue`）：
  - 新增 `reorder_entities`、`reorder_notes`、`reorder_book_outlines` 三个 IPC 命令（累计 69 个）；`EntityCard` 与 `NoteItem` 新增可选 `order` 字段，新建条目默认置顶、旧数据平滑回退更新时间排序；单标签分组下拖排仅重排当前可见项所占全局槽位，不破坏其他标签项顺序。
  - 卷纲、章纲长按排序直接联动目录分卷/章节排序（章纲支持跨卷拖动），并新增章纲页每卷展开/收缩功能；大纲列表各项纵向加厚并收拢总纲行内双按钮释放水平宽度。
- **双端资料头部操作与菜单统一**（`CatalogContextMenu.vue`, `CatalogSidebar.vue`, `MoveToVolumeModal.vue`, `Outline/Entity/NoteListSidebar.vue`）：
  - 桌面端列表统一纯右键菜单（章节与章纲右键补齐「移至分卷」子窗口），头部保持纯图标按钮、标签管理图标统一为 `<Tag />` 且悬停文案精简为「标签」；移动端设定、大纲、笔记全部常显行尾三点菜单，头部操作按钮放大并增加文字「标签」「新建」。
- **设定精致档案卡预览态、自动保存与编辑页三点菜单**（`EntityTabEditor.vue`, `OutlineTabEditor.vue`, `NoteTabEditor.vue`, `useBookContentActions.ts`）：
  - 设定新增只读「精致档案卡风」预览态（已有设定默认预览，新建默认编辑），原保存按钮位替换为「预览 / 编辑」切换按钮，改动改为 1000ms 防抖静默自动保存。
  - 安卓端设定、大纲、笔记详情页（及左抽屉详情页）顶部导航栏右侧统一新增横向三点下拉菜单收纳删除操作（卷纲/章纲为二次确认「清空大纲内容」，不删卷/章本体），电脑端编辑页不额外加三点按钮，并移除原编辑页内独立删除按钮。
- **安卓端底部导航栏切换动画提速**（`base.css`, `MobileBookHubView.vue`, `LobbyView.vue`）：缩短 `pk-tab-fade` 与底部导航按钮按压过渡时长，总切换时长从约 `300ms` 降至约 `145ms`。
- **Windows NSIS 覆盖安装前增加只读路径确认页**（`src-tauri/windows/pages/upgrade-confirm.nsh`, `src-tauri/windows/installer.nsi`）：手动双击覆盖安装已有版本时，在欢迎页后增加 `nsDialogs` 升级确认页，展示当前已装版本与只读不可编辑的安装路径，确认后再执行覆盖安装；软件内一键更新（`/P /UPDATE /R`）保持自动跳过。

### 废弃与移除
- **移除笔记「置顶（`pinned`）」功能**（`models/note.rs`, `storage/note.rs`, `search/mod.rs`, `models.ts`, `workspace.ts`, `NoteListSidebar.vue`, `NoteTabEditor.vue`）：原因——笔记全面支持全书统一长按/拖拽排序且新建默认置顶后，独立置顶开关与优先排序规则已属冗余；Rust `NoteItem` 反序列化对旧版 JSON 或云端历史文件中残留的 `pinned` 字段保持向后兼容忽略。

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

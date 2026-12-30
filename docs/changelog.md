# 变更与决策记录 (Changelog)

> 按时间倒序记录现行版本的重要功能实现、架构调整、接口演进与废弃原因。  
> **历史归档**：[v1.1.0 ~ v1.3.5（2026-12-21 ~ 2026-12-28）](archive/changelog-v1.1-v1.3.md) · [项目启动至 v1.0.1（2026-12-20 ~ 2026-12-21）](archive/changelog-v1.0.md)

---

## 2026-12-30 — 本地防丢稿底座加固、编辑器与副编辑器收口、全局操作锁及组件测试补强（未发版）

### 新增与防丢稿加固（审计第二批：编辑器收口、左抽屉副编辑器与全局交互阻断）
- **P1-1 双端章纲卡改只读预览与唯一大纲保存器收口**（`src/stores/workspace/useChapterDraft.ts`, `src/stores/workspace.ts`, `src/views/desktop/DesktopBookWorkspace.vue`, `src/views/mobile/MobileChapterEditorView.vue`, `src/composables/usePrivacyFocusArbitration.ts`）：
  - 移除 `useChapterDraft.ts` 中的 `outlineSaver` 与双向写回胶水（保留 `chapterOutline` ref 接收外部刷新），双端正文顶部章纲卡改为轻量纯文本只读预览（省去第二个 CodeMirror 实例，隐私模式沿用 `.pk-privacy-surface-dim` 弱化，右上角保留 `BookOpen` 打开独立大纲编辑并统一先刷盘）。
- **P1-1 移动端左抽屉升级为四类对称副编辑器与会话内记忆**（`src/components/mobile/{MobileDrawerChapterPreview,MobileLeftDrawer}.vue`, `src/views/mobile/MobileBookWorkspace.vue`, `src/stores/ui/useMobileNavigation.ts`, `src/stores/modalLauncher.ts`, `src/components/ConflictMergeModal.vue`, `src/components/workspace/BookSearchSidebar.vue`, `src/composables/useBatchFormatting.ts`, `src/App.vue`）：
  - 全屏设定卡详情页补齐挂载 `MobileLeftDrawer`，实现章节/大纲/笔记/设定卡四类主编辑页全对称挂载；统一按 `drawerDocKey === mainActiveDocKey` 裁决主副隔离——同文档统一展示「当前编辑」徽标只读预览且不注册保存器，异文档支持顺手编辑（非当前章支持正文自动保存与标题修改，活跃时长传 `0` 避免双计，标题提交绑定 `loadedChapterId` 并做并发去重，同步更新字数并打通快照/冲突/批量排版/批量替换/导入的章节广播刷新）。
  - `closeMobileLeftDrawer()` 改为收起抽屉时在当前主编辑页会话内保留 `mobileLeftDetail` 记忆，切换或退出主编辑页自动清空；系统返回键 / `Escape` 保持两段式返回（先退回列表清空记忆再关抽屉），并修复 `App.vue` 与 `MobileBookWorkspace.vue` 未判断 `mobileLeftDrawerOpen` 时的返回层误拦截问题。
- **P1-6 编辑器只读态与未就绪/不存在禁输入防护**（`src/editor/createEditor.ts`, `src/components/NovelEditor.vue`, `src/components/workspace/{OutlineTabEditor,NoteTabEditor,EntityTabEditor}.vue`）：
  - `createNovelEditor` / `NovelEditor` 新增 `readonly` Compartment（切只读前先刷输入缓冲）与空白点击拦截；`OutlineTabEditor` 补齐加载中/读盘报错 `AppStateNotice`（含重试按钮与菜单禁用）禁输入，`NoteTabEditor` 与 `EntityTabEditor` 在目标 ID 不存在时展示 `AppStateNotice` 禁止盲输（且支持异步数据到达后自愈），只读抽屉打开历史快照先刷主编辑页并广播恢复结果。
- **P0-3 & P2-4 长章输入缓冲刷写、自动同步前置刷盘与移动端切后台刷盘阻断**（`src/stores/{workspace,sync}.ts`, `src/App.vue`, `src/components/mobile/MobileDrawerChapterPreview.vue`, `src/components/workspace/{OutlineTabEditor,NoteTabEditor}.vue`）：
  - 导出 `flushEditorInputBuffers` 并在 `reloadAfterSync()`、四类编辑器刷新广播/切文档及 `onBeforeUnmount` 卸载前强制刷写（避免父先子后卸载倒置丢缓冲）；`sync.ts` 新增 `setBeforeSyncFlushCallback`，自动/启动/离场同步前强制 `flushPendingSaves()`（失败即中止本轮）；移动端 `visibilitychange` 与新增 `pagehide` 兜底改为检查 `flushPendingSaves()` 返回值，失败时阻断 `syncBeforeLeave`。
- **P1-3 / P1-4 / P1-5 / P1-7 关窗防强杀、WebDAV 设置与高危操作锁全覆盖及僵尸页裁剪**（`src-tauri/src/sync/mod.rs`, `src/stores/{operationLock,sync,workspace,workspace/useWorkspaceTabs,ui/useMobileNavigation}.ts`, `src/composables/useSyncPreviewModal.ts`, `src/components/common/OperationLockOverlay.vue`, `src/components/lobby/{SettingsMePanel,settings/SettingsSync*,settings/SettingsAboutPage}.vue`, `src/components/{SnapshotModal,transfer/TransferDialog}.vue`, `src/App.vue`）：
  - `commitPendingPlan` 与 `refreshPendingPlanAfterStale` 统一纳入 `inFlightSyncPromise` 并在 `useSyncPreviewModal` 中全程共享同一把 `operationLock`；桌面端 `onCloseRequested` 检测到已有活跃 `operationLock` 或 `sync.syncing` 时直接拦截关窗并提示等待，彻底杜绝强杀正在落盘的同步/导入/快照/更新线程（仅关窗新发起的常规退出同步保留跳过按钮）；`endLock(token)` 强制按令牌解锁，防无参误清。
  - 全部手动同步入口、同步设置总览与三子页、维护二次确认弹窗、导入提交（补齐 `import-entities`/`import-chapters` 广播与 `sync.syncing` 拦截）、快照恢复（确认框期成对暂停同步与 `sync.syncing` 拦截）与 Windows 自动更新（拉起安装器后保持锁与暂停态直至进程重启）统一接入 `operationLock`、`busy-change` 返回锁与严格成对的 `pauseAutoSync`/`resumeAutoSync`；`resetSyncBaseline()` 改为成对暂停、成功清定时器而失败恢复调度；后端 `test_connection` 与 `get_remote_storage_usage` 接入 `run_lock.try_lock()` + `mark_active()` 非阻塞忙提示。
  - `reloadAfterSync()` 补齐桌面端僵尸 Tab 裁剪与存活 Tab 标题同步（移动端禁止桌面 Tab 缓存代切章节）、设定/章节广播刷新以及移动端页面栈、设定预览与左抽屉已删文档清理（顶页被删时清空返回栈退回书籍主页并弹 Toast 提示）。

### 新增与防丢稿加固（审计第一批 + 本地保存/快照配置）
- **本机「自动保存与历史快照」设置卡片**（`src-tauri/src/storage/{mod,snapshot}.rs`, `src-tauri/src/commands/snapshot.rs`, `src-tauri/src/lib.rs`, `src/composables/useAutoSaveController.ts`, `src/stores/ui/{useEditorPreferences,../ui}.ts`, `src/components/lobby/{SettingsMePanel,settings/SettingsStoragePage}.vue`, 全站 4 类编辑器自动保存控制器）：
  - 在「设置 → 本地存储」新增「自动保存与历史快照」卡片，支持独立配置本机**停笔自动保存时间**（`1 / 2(默认) / 3 / 5 秒`，存 `localStorage`，通过动态 `delayMs` getter 在全站编辑器实时生效）与**历史快照自动备份间隔**（`1 / 3 / 5(默认) / 10 / 15 / 30 分钟 / 关闭日常自动快照`，存 `.paperkite/snapshots/config.json`，新增 `get_snapshot_config` / `set_snapshot_config` IPC，总 IPC 增至 104）。
  - 取消原 300 字提前触发规则，日常自动快照纯按所选时间间隔执行；关闭日常自动快照时，手动快照与全部系统保护快照仍始终生效。
- **设定卡整卡可读历史快照全覆盖**（`src-tauri/src/storage/{mod,snapshot,entity,trash}.rs`, `src-tauri/src/search/mod.rs`, `src-tauri/src/sync/{engine,conflict}.rs`, `src-tauri/src/transfer/structured/entities.rs`, `src/utils/entitySnapshot.ts`, `src/stores/modalLauncher.ts`, `src/components/SnapshotModal.vue`, `src/components/workspace/{EntityTabEditor,EntityListSidebar}.vue`, `src/views/{desktop/DesktopBookWorkspace,mobile/MobileBookWorkspace}.vue`, `src/components/mobile/MobileLeftDrawer.vue`）：
  - 后端新增 `SnapshotTargetKind::Entity`（存储于 `.paperkite/snapshots/<bookId>/entities/<entityId>/`，回收站彻底清理联动删除），快照保存规范化业务载荷（剔除时间戳与排序防空转），恢复时保留原 ID、`created_at` 与列表顺序原子还原；全面打通日常自动保存、同步覆盖前（`pre-sync`）、批量替换前（`before_replace`）、覆盖导入前（`before_replace`）与冲突裁决前（`pre-conflict-resolve`）。
  - 前端在桌面右栏、设定列表菜单、移动端顶栏与左抽屉全面接入设定卡「历史快照」入口，弹窗中将设定卡快照格式化为干净中文可读排版与行级 Diff（不暴露原始 JSON）。
- **P0-4 快照防丢稿三处缺口修复与弹窗三分组升级**（`src-tauri/src/storage/{snapshot,catalog,outline,note,entity}.rs`, `src-tauri/src/search/mod.rs`, `src-tauri/src/sync/conflict.rs`, `src-tauri/src/transfer/structured/{entities,notes,outlines}.rs`, `src/components/SnapshotModal.vue`）：
  - 章节/大纲/笔记/设定详设在覆写磁盘前若旧稿非空且新内容为空或单次字数骤减 ≥ 200 字，先强制对旧稿留存 `before_drop`（「骤减前保护」）系统快照；非强制自动快照遇空跳过，并将自动快照建档纳入 `book_lock` 内保序。
  - 将快照配额升级为**手动（20）/ 系统保护（20）/ 日常自动（30）三桶独立隔离**，并改为先原子写 `index.json` 成功后再清理淘汰旧 `.json.gz`；`restore_snapshot`、`replace_in_book`、`resolve_conflict` 与大纲/笔记/设定卡 `Overwrite` 导入强制要求保护快照成功，禁吞错。
  - `SnapshotModal` 升级为「全部 / 手动快照 / 系统保护 / 自动快照」四态筛选，系统保护条目高亮提示。
- **P0-5 启动降级保护态后端硬拦截与前端 fail-closed**（`src-tauri/src/error.rs`, `src-tauri/src/commands/*.rs`, `src/App.vue`）：
  - 新增 `PaperkiteError::StartupDegraded`（`STARTUP_DEGRADED`）与 `StartupHealth::ensure_healthy()`，在全部业务读写/同步/快照/回收站/导入导出/字体/检索命令入口硬拦截（仅放行启动诊断、索引重建、救援目录与日志相关命令）；前端 `App.vue` 查询启动状态失败时改为 fail-closed 进入恢复提示页。
- **P2-1 批量排版与批量替换中途报错部分落盘同步**（`src-tauri/src/storage/catalog.rs`, `src-tauri/src/search/mod.rs`, `src/composables/useBatchFormatting.ts`, `src/components/workspace/BookSearchSidebar.vue`）：
  - 多篇循环写盘中途报错时，后端对前序已落盘项仍提交 `book.json` 与 `daily-stats.json` 并同步工作区字数，前端在 `finally` 中同步刷新内存草稿、目录树与变更广播。

### 测试补强
- **测试 DOM 环境统一迁移至 `jsdom` 并移除 `happy-dom`**（`package.json`, `AGENTS.md`, `src/utils/markdown.dom.test.ts`, 全仓 11 个组件测试文件）：
  - 实测 `happy-dom 21.0.4 + dompurify 3.5.2` 存在 `Node.prototype.nodeName` 返回空串与 `NodeIterator` 缺失 pre-removing steps 叠加缺陷导致清洗中止；卸载 `happy-dom` 改用 DOMPurify 官方支持的 `jsdom`（按文件头 `// @vitest-environment jsdom` 启用，纯逻辑单测维持默认 `node` 环境），避免维护双 DOM 依赖并新增 `src/utils/markdown.dom.test.ts` 补齐真实 DOMPurify + `afterSanitizeAttributes` 端到端安全测试。
- **四大模块 11 个核心组件 Vue 真实挂载交互测试全量落地**（`src/test-utils/componentHarness.ts`, `src/components/lobby/{BookEditModal,BookshelfPanel}.test.ts`, `src/components/{GlobalSearchModal,SnapshotModal,SyncPreviewModal,ConflictMergeModal}.test.ts`, `src/components/workspace/BookSearchSidebar.test.ts`, `src/components/transfer/TransferDialog.test.ts`, `src/components/mobile/mobileSwipeSheets.test.ts`, `src/composables/useGlobalSearch.test.ts`, `src/components/lobby/statsAndSettingsGuard.test.ts`）：
  - 抽取轻量共享测试脚手架 `componentHarness.ts`（统一注入 `v-backdrop-close`、Pinia、popover/DOM 清理与 `getActiveDialogCount()` 栈清零守卫，以及 IME/Touch/Pointer 事件构造器）。
  - 完整覆盖异步回填脏标记、IME 合成态回车守卫、递增 `seq` 乱序丢弃、批量替换二次核对与锁定、跨上下文工作流弹窗二级返回与未保存草稿确认、导入导出临时书包清理与降级下载，以及移动端三手势弹层嵌套 `dialogStack`、离场防误触、真实 DOMPurify 渲染与移动端焦点回弹保护。
  - 补齐 `useGlobalSearch.test.ts` 运行态与取消边界缺口，并精简 `statsAndSettingsGuard.test.ts` 中已被 AST 守卫与真实挂载测试覆盖的 `BookshelfPanel` 重叠源码字符串断言（全仓 `:hover` / `z-index` / AST / CSS 变量架构守卫全部保留）。

### 缺陷修复
- **书内查找与替换搜索/替换双向防并发重入**（`src/components/workspace/BookSearchSidebar.vue`）：为 `runReplaceSelected` 补充 `searching.value` 守卫（与按钮禁用态一致）；在 `replacing.value` 执行期间同步守卫 `runSearch`/`clearSearch`/`handleSearchKeydown` 并禁用搜索框、清空按钮、替换输入框与查找选项控件（同时保留替换收尾内部重搜与切书强制清理通路）。
- **书架手动排序边界、失败回退与封面上传防串写/乱序**（`src/components/lobby/BookshelfPanel.vue`）：将右键/更多菜单中「前移一位/后移一位」的禁用判断改为基于稳定手动序（`order` + `id`）；为 `moveBookManual` 增加 `reordering` 并发锁并将 `ui.bookSortMode = "manual"` 延后至 `reorderBooks` 成功之后；封面上传在异步压缩前快照目标 `bookId` 并按书递增序号，杜绝跨书错写与同书慢压缩覆盖新图。
- **全库查找非就绪态重置对齐**（`src/composables/useGlobalSearch.ts`）：`!isRuntimeReady()` 分支同步清理 `lastSearchedQuery` 与 `collapsedBookIds`，与 `clearSearch()` 保持一致。
- **跨上下文弹窗与移动端手势弹层并发/离场边界加固**（`src/components/{SnapshotModal,ConflictMergeModal,SyncPreviewModal}.vue`, `src/composables/useSyncPreviewModal.ts`, `src/components/transfer/TransferDialog.vue`, `src/components/mobile/{MobileBottomSheet,MobileEntityPreviewSheet,MobileLeftDrawer}.vue`）：
  - 修复桌面端 `SnapshotModal` 删除当前选中快照后因 `acting` 锁拦截未自动选中下一条的问题，并补充卸载时递增 `listSeq`/`readSeq` 防止在途请求污染错误态。
  - 将 `TransferDialog` 写盘成功后的刷新/回读/开书副作用与导入结果解耦（单独上报 `ws.setError` 而不误报导入失败诱导重复提交）；为 `ConflictMergeModal` 与 `SyncPreviewModal` 补齐确认后并发状态复核、卸载守卫与忙碌态视图按钮禁用。
  - 为 `MobileBottomSheet`/`MobileEntityPreviewSheet` 下拉关闭与 `MobileLeftDrawer` 遮罩关闭接入离场态保护，为左抽屉滑动刷盘补 `.catch` 复位，并清理陈旧晋升 ID。

---

## 2026-12-29 — v1.5.0：双端 UI 三层形态规范落地、设置页升级、本机自定义字体与 WebDAV 体验升级

### 新增与优化（包 3 & 包 4）
- **三层界面形态规范落地：回收站单一形态化、全库查找重构与五大跨上下文工具页统一（包 3）**（`src/components/lobby/settings/SettingsTrashPage.vue`, `src/components/common/AppWorkflowShell.vue`, `src/styles/searchShared.css`, `src/utils/searchHighlight.ts`, `src/composables/useGlobalSearch.ts`, `src/components/{GlobalSearchModal,SyncPreviewModal,SnapshotModal,ConflictMergeModal}.vue`, `src/components/transfer/TransferDialog.vue`, `src/components/workspace/BookSearchSidebar.vue`, `src/stores/ui/{useSidebarViewState,useEditorPreferences}.ts`, `src/App.vue`, `src/views/**`）：
  - 将回收站迁入【我的】→【回收站】原生子页面（复用 `SettingsSelectRow`、`AppStateNotice` 与多级过渡动画，操作执行期联动 `meSubpageBackLocked` 锁返回），移除书内重复回收站入口并兼容过滤老版本 `localStorage` 中残留的 `"trash"` 快捷工具 ID。
  - 新增跨上下文工具页外壳 `AppWorkflowShell` 与共享搜索样式 `searchShared.css`：将全库查找、导入导出、云端变更预览、历史快照、冲突合并 5 类大工具页统一为桌面居中大浮层 + 移动端 48px 顶栏/`--pk-safe-top/bottom` 安全区/右进右出滑入子页（`pk-workflow-page`）。
  - 重构 `GlobalSearchModal` 与 `useGlobalSearch`：双端样式全面对齐书内查找（胶囊搜索框、查找选项滤镜、带命中计数的可换行范围芯片、可折叠按书分组卡片、纯文本安全 `<mark>` 高亮切片与底栏全部展开/收起汇总），保留递增 `searchSeq` 并发守卫与保存前刷盘校验。
- **标准弹窗视觉骨架与移动端三手势弹层收敛（包 4）**（`src/components/common/AppDialogFrame.vue`, `src/components/lobby/BookEditModal.vue`, `src/styles/mobileSheetShared.css`, `src/composables/{useDrawerSwipeGesture,useSheetDragGesture}.ts`, `src/components/mobile/{MobileBottomSheet,MobileEntityPreviewSheet,MobileLeftDrawer,MobilePunctuationBar}.vue`, `src/components/lobby/{AuthorProfileModal,BookshelfPanel}.vue`, `src/components/workspace/{CreateItemModal,QuickToolsConfigModal,TagManagerModal,BatchMoveVolumeModal,BatchTagModal}.vue`, `src/components/catalog/{CatalogRenumberModal,MoveToVolumeModal}.vue`, `src/views/mobile/MobileBookHubView.vue`, `src/styles/{modalA11yGuard,scopedCssGuard}.test.ts`）：
  - 在 `AppModalShell` 之上新增标准视觉壳 `AppDialogFrame`（统一 `--z-dialog`、`pk-modal` 过渡动效、`aria-labelledby` 关联与触屏 `:hover` 守卫），合并 `BookshelfPanel` 与 `MobileBookHubView` 两处重复书籍编辑弹窗为独立 `BookEditModal`，将全部 11 处标准短表单弹窗收口至 `AppDialogFrame`（`CreateItemModal` 通过 `getCardEl()` 保留 FLIP 高度动画）。
  - 抽离移动端通用滑出关闭手势 `useDrawerSwipeGesture` 与 `mobileSheetShared.css`，为 `useSheetDragGesture` 补齐 `onTouchCancel` 高度回弹保护；将 `MobileBottomSheet`、`MobileEntityPreviewSheet`、`MobileLeftDrawer` 全部接入 `dialogStack`（焦点/`Esc` 管理且不误弹软键盘）与 `@touchcancel` 复位，层级统一切换至 `--z-drawer`/`--z-sheet`/`--z-sheet-preview`。
  - 升级 `modalA11yGuard.test.ts` 与 `scopedCssGuard.test.ts`：覆盖三类浮层壳、三手势弹层 `dialogStack`/`@touchcancel` 约束及 `searchShared.css`/`mobileSheetShared.css` CSS 变量全量校验。
- **缺陷修复（包 3 & 包 4 审查与发版前收口）**：
  - 将硬件 `Escape` 与 Android 物理返回键统一收口至 `dialogStack`（`tryCloseTopDialog` + `subscribeDialogStack` + `registerTopPopover` + `isLeaving` 离场跳过 + `AppModalShell.escapeAsBack`），消除 `App.vue` 捕获阶段双重触发、专注模式误退、拖拽 `Escape` 误关弹窗及 Android 返回键绕过二级弹窗/下拉/筛选浮层问题；新增 `--z-toast`（`340`）防止报错/提示横幅被弹窗遮罩压住。
  - 新增 `AppDialogPortal` 配合单根 `AppDialogFrame` 恢复全部标准弹窗离场过渡动画，修复移动端 `pk-workflow-page` 离场瞬消与 `AppWorkflowShell` 横向安全区、空插槽底栏、安全区/`dvh`、拖拽幽灵传送与 `CreateItemModal` FLIP 时机；消除 `SnapshotModal` 移动端双层顶栏与切快照误恢复风险、`BookshelfPanel` 异步拉简介未完/失败静默清空原简介、`TransferDialog` 导入/预览期控件未锁死、`ConflictMergeModal` 移动端网格断层与草稿确认重入、`TagManagerModal` 漏报错及 `BookSearchSidebar` 替换大小写与参数快照问题；清理 `MobileChapterEditorView` 残留旧左抽屉死 CSS。
  - 加固移动端手势陈旧 fling 过滤（90ms）、下拉关闭不闪回弹、左抽屉可编辑/横滚起点屏蔽、离场不瞬跳及移动端焦点回弹跳过可编辑节点（防误弹软键盘），统一 `pk-sheet-*` 共享类名前缀与横向安全区；将静态守卫全面升级为全仓 `import.meta.glob` 裸 `:hover` 扫查 + Vue SFC AST（含 `AppDialogPortal` 单子元素契约），引入 `happy-dom` + `@vue/test-utils`（按文件启用，纯逻辑测试保持 `node` 环境）并补齐 `AppDialogFrame` / `AppDialogPortal` / `AppWorkflowShell` / `SettingsTrashPage` 真实挂载交互单测。

### 新增与优化（包 1 & 包 2）
- **双端本机自定义字体（零 CSP 放宽、先校验再落盘）**（`src-tauri/src/storage/font.rs`, `src-tauri/src/commands/font.rs`, `src-tauri/src/{storage/mod,commands/mod,lib}.rs`, `src/stores/ui/{useCustomFont,useAppearanceSettings}.ts`, `src/components/lobby/settings/SettingsEditorPage.vue`, `src/components/lobby/SettingsMePanel.vue`, `src/components/workspace/AssistAppearanceSection.vue`, `src/App.vue`）：
  - 新增 6 个自定义字体 IPC（IPC 总数增至 102，废弃中间态直写命令 `import_custom_font`）：`get_custom_font_info`、`pick_custom_font_candidate`、`read_custom_font_bytes`（支持按 `token` 读取内存候选或已落盘字体，走 `tauri::ipc::Response` 原始二进制直传）、`commit_custom_font_import`、`discard_custom_font_import`、`clear_custom_font`；字体存放于 `<appDataDir>/fonts/`，严格隔离于工作区与 WebDAV 同步，启动后台清扫顺带回收其超时 `.tmp`。
  - 后端强制校验 `.ttf`/`.otf`/`.woff2` 魔术字节、SFNT/WOFF2 表头结构（含 WOFF2 尾随字节与表数上限）与 `32 MiB` 上限；采用「受控 `.pending-<ulid>.tmp` 暂存（5 分钟 TTL、消除 32 MiB 常驻内存）+ 前端 `FontFace.load()` 验证通过后再提交」与版本化文件名 `custom-font-<ulid>.<ext>` 原子重命名落盘（统一 `FONT_IO_LOCK -> PENDING_FONT_CANDIDATE` 单向锁序，写/移新文件 → 原子提交 `meta.json` → 删旧文件，启动清扫同步回收孤儿字体），确保损坏字体或并发清理绝不破坏已生效旧字体；Android 复用 SAF 暂存（补全常见字体 MIME 别名）并经 RAII 守卫在任意路径下立即清理。
  - 前端将自定义字体状态独立拆出为 `useCustomFont.ts`（带 `seq` 竞态防回写与运行期缺失自愈）；排版设置页在正文字体下方常驻「导入本机字体」行（已导入时提供「更换字体」与「删除」），仅导入成功后才在正文字体下拉框与写作快捷外观栏显示「自定义字体」。
- **全站安全区与层级 Token、通用展示原语、7 项设置下拉升级与【我的】多级过渡动画**（`src/styles/{tokens,base}.css`, `src/components/common/{AppSelect,appSelectPosition,AppStateNotice,AppConfirmDialog}.vue/.ts`, `src/components/lobby/{StatsOverviewPanel,SettingsMePanel}.vue`, `src/components/lobby/settings/{settingsShared.css,SettingsSelectRow,SettingsSwitchRow,SettingsSyncPage,SettingsSyncPolicyPage,SettingsSyncServerPage,SettingsSyncMaintenancePage,SettingsAppearancePage,SettingsEditorPage,SettingsNumberingPage}.vue`, `src/stores/ui/useSidebarViewState.ts`）：
  - 补全 `--pk-safe-top/bottom`、统一 `--z-*` 浮层层级表（`AppConfirmDialog` 同步切至 `--z-confirm` 避免与 `--z-popover-select` 同级冲突）、共享 `@keyframes pk-spin`（清理 8 处重复定义）与 `.pk-workflow-page-*` / `prefers-reduced-motion` 规则。
  - 新增 `AppStateNotice`、`SettingsSelectRow`、`SettingsSwitchRow`；增强 `AppSelect` 支持 `description` 两行排布、窄屏右对齐展开钳制（≤260px）、`combobox` 无障碍关联、同步监听器防泄漏及 `Tab` / `disabled` 自动关闭。
  - 将 7 项指定设置（同步模式、正文字体、作用文档、段落空行、分卷/章节/跨分卷编号）统一升级为「左主副标题 + 右下拉框」并保留动态规则/预览说明；为【我的】多级子页接入 `navigateMeSubpage`、`meSubpageDirection` 与双端过渡动画（移动端视差左右滑动 / 桌面端 85ms 淡入）。
- **缺陷修复（包 1 & 包 2 审查与发版前收口）**：移除「数据」页冗余刷新按钮并完善加载/错误重试/空态区分与在飞去重；回收站补首屏加载失败重试与加载期禁操作；`AppSelect` 扩展 `hint` 窄屏宽菜单、滚出视口自动收起与返回栈接入；`SettingsMePanel` 按子页来源守卫返回锁并记忆返回滚动位置；全仓收敛 `:hover` 至 `@media (hover: hover) and (pointer: fine)` 根除 Android 触屏高亮粘滞；修复移动端 `.pk-workflow-page-*` 过渡与减弱动态效果覆盖。

### 缺陷修复（WebDAV 与工作区收口）
- **修复 WebDAV「清空云端数据」在坚果云报 403**（`src-tauri/src/sync/webdav.rs`）：保留云端同步根目录壳子（兼容坚果云对顶层同步目录的 `DELETE` 限制），通过 `PROPFIND Depth: 1` 动态枚举并清空全部子项且固定将 `sync-manifest.json` 排最后删除；根层直接子项及子目录整删被拒（`403/405/409/423`）触发的递归兜底均在删除该层前校验 300 项数量上限与 12 层深度上限以防误清与限流；补齐严格路径前缀守卫与本地 `TcpListener` 回归单测。
- **修复 `.zip` 书包导入与快照恢复后封面需重启才显示**（`src/stores/workspace.ts`, `src/components/transfer/TransferDialog.vue`, `src/stores/modalLauncher.ts`, `src/stores/workspace.test.ts`）：导入 `.zip` 与快照恢复刷新工作区后立即同步调用 `ws.refreshBookCovers()`；为 `refreshBookCovers` 增加并发 `coverRefreshSeq` 守卫并在 `deleteBook` 成功后同步作废在飞刷新与清理封面缓存。
- **修复移动端/窄视口报错条与 Toast 挤压变窄**（`src/App.vue`, `src-tauri/src/sync/{engine,preview}.rs`）：消除 `.error-banner` 与移动端 `.toast-banner` 的 `left: 50%; transform: translateX(-50%)` 窄条挤压，改为左右对称撑开并补齐长文换行；统一 `engine.rs` 与 `preview.rs` 的云端为空护栏引导文案。
- **包 D 审查 3 处轻量收口**（`TransferPathGuard.kt`, `TransferPathGuardTest.kt`, `src-tauri/src/storage/mod.rs`, `src-tauri/src/transfer/staging.rs`, `src/utils/dateFormat.ts`, `TrashModal.vue`, `SettingsAboutPage.vue`）：修正文件名截断后可能残留尾点号并补 JUnit 单测；`copy_staged_to_destination` 复用 Unix 父目录 `sync_parent_dir`；将全站剩余两处裸 `new Date(...)` 收口至 `dateFormat.ts`（新增 `formatDateYmd`）。

### 新增与优化
- **WebDAV 设置迁为原生多级设置页并新增「查询云端占用」**（`src-tauri/src/sync/mod.rs`, `commands/sync.rs`, `lib.rs`, `src/api/tauri.ts`, `src/types/models.ts`, `src/stores/sync.ts`, `src/stores/ui/useSidebarViewState.ts`, `src/components/lobby/SettingsMePanel.vue`, `src/components/lobby/settings/SettingsSync{Page,ServerPage,PolicyPage,MaintenancePage}.vue`）：
  - 新增只读 IPC `get_remote_storage_usage`（IPC 总数增至 96），恒定 2 次请求统计云端总占用、当前有效占用、历史旧对象及超 24 小时可清理体积。
  - 按「我的 → 设置」既有导航体系拆分为「WebDAV 云同步」总页 + 3 个平行子页（服务器与账号配置、同步策略设置、同步维护与数据清理），策略页复用 `AppSelect` 与脏态驱动保存，维护页高危动作接入全屏操作锁，加载期锁定返回按钮与 Android 返回栈。
- **云端变更预览确认页重构、同步完成提示统一与桌面端右上角同步按钮**（`src-tauri/src/sync/{engine,preview}.rs`, `src/composables/useSyncPreviewModal.ts`, `src/components/SyncPreviewModal.vue`, `src/utils/syncStatusTooltip.ts`, `src/components/shell/{DesktopTopBar,DesktopStatusBar}.vue`, `src/App.vue`）：
  - 预览列表新增单行横向滚动分类选项卡（`全部 / 章节 / 设定 / 大纲 / 笔记 / 其他`，0 项分类隐藏），各页内展示当前分类统计胶囊，`merge` 在 UI 统一归并展示为 `修改` 且详情页去除冗余三路合并提示条。
  - 详情页「仅看变动行」上下保留 1 段上下文并支持点击折叠条局部展开；「查看全文」改为无红绿标记的纯净通读（删除项展示本机待删全文并附轻提示）。
  - 同步完成提示统一为方向汇总（`同步完成：拉取 N、推送 M`，仅显非零项）；电脑端右上角新增带状态色、旋转动画与冲突/待确认圆点的同步按钮。

### 变更与废弃原因
- **移除 `src/components/TrashModal.vue` 及书内重复回收站入口**（`App.vue`, `LobbyView.vue`, `BookWorkspaceView.vue`, `DesktopBookWorkspace.vue`, `MobileBookWorkspace.vue`, `MobileBookHubView.vue`, `MobileChapterEditorView.vue`, `MobileBottomSheet.vue`, `useEditorPreferences.ts`）：原因——回收站属于固定导航目的地而非写作高频动作，统一迁入【我的】→【回收站】原生子页以贯彻三层界面形态规范并消除桌面/移动双形态与书内入口冗余（读取本地快捷工具配置时自动过滤历史 `"trash"` ID 确保升级无报错）。
- **移除 `src/components/SyncSettingsModal.vue` 悬浮窗**（`App.vue`, `LobbyView.vue`, `SettingsMePanel.vue`, `modalA11yGuard.test.ts`）：原因——原 1,194 行单弹窗承载过多服务器/策略/维护表单，桌面与移动端均过重；迁为原生多级设置页后与现有「设置 / 关于」体验一致且更利于维护。
- **全站「仅手动同步」统一更名为「手动同步」**（`SettingsSyncPolicyPage.vue`, `useSyncPreviewModal.ts`）：原因——与「自动同步」对仗更简洁直白。

---

## 2026-12-28 — v1.4.0：云端拉取预览确认、安全防线、大书性能双端体验与工程收官（包 B/C/D 全闭环）

### 低危工程细节、架构债与测试盲区全量闭环（包 D，8 项）
- **`P2-04` 前端边界校验、日期兜底、行为型统一弹窗外壳与死代码清理**：新建 `dialogStack.ts` 与 `AppModalShell.vue`（全局模态栈、Tab 焦点环、Esc 顶层裁决、执行期禁关与焦点回弹），迁移全站模态弹窗并增设 `modalA11yGuard.test.ts`；补齐 `AppSelect`/`AppContextMenu` 键盘导航、配置数值边界钳位与 `dateFormat.ts` 防 `Invalid Date`；删除零引用 `src/styles/modal.css` 并在删书时回收侧栏状态。
- **`P2-05` 原子写盘加固、启动清扫与 `book_locks` 自动回收**：`atomic_write_bytes` 与导出落盘复用 Windows 杀软瞬时占用短重试 + Unix 父目录 `sync_all()`；启动后台 1h TTL 清扫孤儿 `.tmp`/暂存文件；`book_locks` 改用 `Weak<Mutex<()>>` 自动回收。
- **`P2-06` 轻量冲突计数与手动墓碑清理**：新增 `count_conflicts` 加速状态轮询；`prune_remote_blobs` 联动走 `If-Match` CAS 清理过期删除墓碑（保底留 1 条防触发空清单护栏）。
- **`P2-07` SemVer 2.0.0 与删章/恢复每日统计联动**：更新器严格按 SemVer 2.0.0 比对预发布号；删章、删卷连删章与回收站恢复章节同步刷新 `daily-stats.json`。
- **`P2-08` 安装包、冷启动防闪白、Keystore `v2:` AAD 无损升级与 Capabilities 拆分**：NSIS 锁定既有安装路径；`public/theme-init.js` 消除深色冷启动闪白；Android Keystore 升级 `v2:` 封包与账号键 GCM AAD 并无损迁移 `v1`；收敛 `targets: ["nsis"]` 并拆分跨端/桌面 `capabilities`。
- **`P2-09` / `O-04` / `O-06` 构建收口与 Android 插件单测**：收口单一 Cargo Workspace 并清零 clippy；Vite 8 分包与霞鹜文楷按需加载；4 个 Android 插件抽离纯 JVM helper 并接入发版前 JUnit + Rust workspace 单测门禁。

### 云端同步拉取前预览确认与同步设置 UI 升级（里程碑 2）
- 新增两阶段拉取预览后端（`sync/preview.rs` 与 5 个异步 IPC，IPC 总数增至 95）与 `SyncPreviewModal.vue`：默认拉取前暂存差异供确认，支持确认应用（`SYNC_PLAN_STALE` 过期自动刷新）、另存可读 `.zip` 与取消切回手动同步；写作中途后台同步挂起 `pending_pull` 不打断输入。
- 统一全局 `.pk-switch` 椭圆滑动开关并升级重置基线说明。

### 大书性能与双端体验全量闭环（包 C，9 项）
- Android SAF 导出/导入迁至后台线程 64 KiB 流式读写，Rust 书包导入导出全链路流式化并支持原生路径直读（IPC 总数增至 90）。
- 目录/内容/检索/快照命令全量 `async + spawn_blocking`，同步接入流式哈希与保守 `(size, mtime)` 缓存，前端补齐 `chaptersByVolumeMap`、`content-visibility: auto` 长列表懒渲染与 Myers 步数预算防卡顿。
- 全面加固拖拽状态机、边缘手势、IME 组合态保护、Android Predictive Back 动态返回拦截与三主题系统栏/横屏挖孔适配；补齐 TXT 原子建书回滚、透明图压缩保留通道与浮层防溢出。

### 安全防线全量闭环（包 B，7 项）
- 启用精确生产 CSP / `devCsp`、Markdown 严格标签白名单（禁 `<img>`）与 `https://` 外链系统浏览器统一拦截。
- 更新器锁定本仓路径、逐跳 HTTPS 重定向、私有隔离目录与强制 `SHA256SUMS.txt` 校验；全链路补齐图片/快照/WebDAV/ZIP/TXT 体积与数量上限及导入失败硬回滚。
- 升级日志 32 键滑动去重、硬上限截断与全量脱敏；加固 Android SAF 受控目录白名单；实现 Android 构建与签名物理隔离并锁定全部 Actions SHA 与工具链版本。

### 变更与废弃原因
- **废弃 `remoteBasePath` 为空（直写 WebDAV 根目录）**：防止清理误删网盘根目录，前后端统一校验必填且禁 `.`/`..`。
- **移除外链 `http://` 与 `window.open` 兜底、移除 Windows 无校验直装更新**：统一走 `https://` 系统浏览器与强制 `SHA256SUMS.txt` 校验。

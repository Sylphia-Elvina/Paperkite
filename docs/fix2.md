# 包 3 & 包 4 代码审查修复记录（fix2）

> **日期**：2026-12-29  
> **范围**：基于包 3（回收站单一形态化、全库查找重构与五大跨上下文工具页统一）与包 4（标准弹窗视觉骨架 `AppDialogFrame`、`BookEditModal` 合并、移动端三手势弹层收敛与静态守卫）的独立代码审查结果，完成全部 7 High / 9 Medium / 6 Low-Nit 问题修复、架构收口与运行时测试补强。

---

## 一、核心架构与导航契约收口

### 1. 统一 `dialogStack` 为硬件 `Escape` 与 Android 物理返回键的唯一 LIFO 裁决源（H1 / H2）
- **问题根因**：
  1. `App.vue` 在捕获阶段（`capture: true`）监听 `Escape` 且未调用 `event.preventDefault()`，导致与冒泡阶段的 `dialogStack.ts` 连续双重触发：`SyncPreviewModal` 详情页按 `Escape` 会退回列表后立刻弹出取消确认框、列表页连弹两次确认框，`SnapshotModal` 移动端详情页跳过 `handleBackPress()` 直接关闭整个工具页，`ui.focusMode` 开启时按 `Escape` 会同时退出专注模式并关闭栈顶弹窗。
  2. `App.vue` 的 `handleAppBackNavigation()` 未查询 `dialogStack` 栈顶，也未感知组件局部状态弹窗（`QuickToolsConfigModal`、`MoveToVolumeModal`、`BatchMoveVolumeModal`、`CreateItemModal`、`TagManagerModal`、`BatchTagModal`、`CatalogRenumberModal`、`AuthorProfileModal` 等），导致 Android 返回键直接绕过二级弹窗并误关底层 `MobileBottomSheet`、`MobileLeftDrawer` 甚至章节编辑页。
- **修复方案**（`src/utils/dialogStack.ts`, `src/components/common/AppModalShell.vue`, `src/components/common/AppWorkflowShell.vue`, `src/App.vue`, `src/composables/useSyncPreviewModal.ts`）：
  - `dialogStack.ts` 新增响应式订阅 `subscribeDialogStack(listener)`、栈顶统一关闭入口 `tryCloseTopDialog()`（遵守 `canClose()`，禁关时返回 `true` 阻止穿透）与共享可编辑节点判定 `isEditableFocusTarget` / `restoreFocusSafely(el, { skipEditable })`。
  - `AppModalShell.vue` 新增 `escapeAsBack?: boolean` 与 `back` 事件，离场过渡期（`pk-modal-leave-active` / `pk-workflow-page-leave-active`）防重入；`AppWorkflowShell.vue` 将 `:escape-as-back="customBack"` 与 `@back` 透传给 `AppModalShell`，使二级详情返回在硬件 `Escape` 与 Android 返回键下完全一致。
  - `App.vue` 订阅 `dialogStack` 活跃计数纳入 `hasActiveBackLayer`；`handleAppBackNavigation()` 在操作锁、右键菜单与系统确认框之后直接委托 `tryCloseTopDialog()`；`handleGlobalKeydown(Escape)` 不再重复关闭已入栈浮层，仅在 `getActiveDialogCount() === 0` 时退出 `focusMode`，并清理 4 个冗余组件 `ref`。
  - `useSyncPreviewModal.ts` 为 `handleCancel()` 补齐 `cancelConfirmOpen` 重入保护。

### 2. 新增 `AppDialogPortal` 与单根 `AppDialogFrame`，恢复全站标准弹窗完整进出场动画（H7 / M5 / M7）
- **问题根因**：
  1. 原 `AppDialogFrame` 将 `<Teleport to="body"><Transition name="pk-modal" appear>` 内置在组件内部，而全部 11 处业务弹窗调用方均以父级 `v-if` 卸载整个组件，导致只有入场动画、关闭瞬间无离场动画。
  2. `AppDialogFrame` 的 `Boolean(slots.footer)` 存在 Vue 条件/注释空插槽误判；mask 写死 `padding: 20px` 缺少 `--pk-safe-*` 与 `82dvh` 动态高度；`#outside` 拖拽幽灵直挂 `<AppModalShell>` 下会被 `.pk-modal-*-active > *` 误命中；卡片常驻无必要的 `will-change: transform`。
- **修复方案**（`src/components/common/AppDialogPortal.vue`, `src/components/common/AppDialogFrame.vue`, `src/components/common/AppWorkflowShell.vue`, `src/styles/base.css` 及全部 12 个宿主文件中的 22 处调用点）：
  - 新建 `AppDialogPortal.vue`（封装 `<Teleport to="body"><Transition name="pk-modal"><slot /></Transition></Teleport>`），在全部 22 处弹窗挂载点包裹单一 `v-if` 标准弹窗，同时将 `AppDialogFrame` 收敛为单根 `<AppModalShell>`（与 `AppWorkflowShell` 同构），完整恢复入场与离场过渡，并在 `base.css` 为 `.pk-modal-leave-active` / `.pk-workflow-page-leave-active` 补充 `pointer-events: none`。
  - `AppDialogFrame` 与 `AppWorkflowShell` 改用递归 `hasRenderableVNodes()` 过滤 `Comment` / 空 `Text` / 空 `Fragment`，根治空底栏占位条；`AppDialogFrame` 补齐四边 `--pk-safe-*` 与 `82dvh`，移除常驻 `will-change` 与 `#outside` 插槽。
  - `QuickToolsConfigModal` 与 `TagManagerModal` 的拖拽幽灵改为放置于 `<AppDialogFrame>` 默认插槽末尾的 `<Teleport to="body">`，保持弹窗组件单根且彻底脱离 `pk-modal` 过渡子选择器。

### 3. 全局通知层级令牌化与 `SnapshotModal` 移动端单层顶栏收口（H3 / H4 / H6）
- **层级回归修复（H3）**（`src/styles/tokens.css`, `src/App.vue`）：新增 `--z-toast: 340`（高于 `--z-dialog: 220` 与 `--z-confirm: 330`），替换 `App.vue` `.toast-banner`（原 `110`）与 `.error-banner`（原 `120`，改为 `calc(var(--z-toast) + 1)`），修复标准弹窗提交失败时报错横幅被遮罩盖住及与工作流页撞层的问题。
- **`SnapshotModal` 单层顶栏（H4）**（`src/components/SnapshotModal.vue`）：向 `AppWorkflowShell` 传入 `:custom-back="ui.isMobileViewport && mobileDetailOpen"` 与 `@back="mobileDetailOpen = false"`，移动端详情态通过 `#title` 与 `#header-actions` 切换顶栏内容，删除 `.mobile-detail-layer` 内冗余的第二条 48px `.mobile-detail-head` 及无引用死 CSS（`.close-btn` 等），消除双层 96px 顶栏与返回箭头行为割裂。
- **全量清理残留裸 `:hover`（H6）**（`SyncPreviewModal.vue`, `SnapshotModal.vue`, `ConflictMergeModal.vue`, `TransferImportPanel.vue`, `App.vue`）：将全部残留裸 `:hover` 收敛至 `@media (hover: hover) and (pointer: fine)` 并补齐 `:active` 触屏按压反馈；同步删除 `SyncPreviewModal.vue` 无引用 `.head-titles` 死 CSS。

---

## 二、包 3 工具页、搜索与包 4 弹窗 / 手势细节修复

1. **搜索竞态、一致性与安全区对齐（M1 / M6 / L3 / L5）**：
   - `BookSearchSidebar.vue`：`clearSearch()` 补充 `searchSeq += 1; searching.value = false;`，`onBeforeUnmount` 递增 `searchSeq`；`runSearch()` 返回 `Promise<boolean>`，前置重搜失败时立即中止 `runReplaceSelected()`；`searching.value = true` 提前至 `flushPendingSaves()` 前；范围 Chip 升级为 `role="tablist"` + `<button type="button" role="tab" :aria-selected>`，外部点击监听统一为 `document pointerdown`，补全按钮 `type="button"` 与 `aria-label`。
   - `GlobalSearchModal.vue`：底栏汇总迁入 `AppWorkflowShell` 的 `#footer` 插槽，消除移动端安全区色差。
2. **工具页既有边界加固（L6）**：
   - `ConflictMergeModal.vue`：新增 `handleRequestClose()`，当 `manualEdited` 为真时关闭前经 `dialog.confirm` 二次确认防止误丢手动合并草稿。
   - `TransferDialog.vue`：新增递增 `previewSeq` 守卫覆盖 `runPreview`、文件选取、原生书包预览、重置与卸载，过期暂存文件自动清理。
3. **`BookEditModal` 脏态保护与全部标准弹窗体验打磨（H5 / M6 / M7 / L1 / L2 / L5 / L6）**：
   - `BookEditModal.vue` 拆开监听 `mode`、`initialTitle`、`initialSummary` 并维护 `titleDirty`/`summaryDirty`，彻底防止异步拉取 `editSummary` 覆写用户已输入内容；`MobileBookHubView.vue` `handleCloseInternalOverlay()` 补 `if (!savingEdit.value)` 双保险锁。
   - `CreateItemModal.vue` 延迟首次 `captureCardTop()` 至 230ms 入场动画后（卸载清理定时器），避免采样 `pk-modal` 入场插值位置。
   - `TagManagerModal.vue` 新增异步 `busy` 锁禁用拖拽/按钮并透传 `:close-disabled="busy"`；`CatalogRenumberModal.vue` 通过 `.renumber-body` + `.renumber-list { min-height: 0 }` 固定顶部说明不随列表滚动。
   - 全站表单、确认框与搜索输入（`BookEditModal`、`AuthorProfileModal`、`CreateItemModal`、`BatchTagModal`、`MobilePunctuationBar`、`AppConfirmDialog`、`GlobalSearchModal`、`BookSearchSidebar`）统一改用 `@keydown.enter` 并守卫 `event.isComposing || event.keyCode === 229`。
   - 移除 10 处与可见 `title` 不一致的冗余 `aria-label`（默认复用 `AppDialogFrame` 自动 `aria-labelledby`）；为表单主输入框补桌面端 `data-autofocus`；补齐 `AuthorProfileModal` / `MobilePunctuationBar` / `AppConfirmDialog` 缺失的 `type="button"` 与触屏 `:active` 反馈；`MobilePunctuationBar` 拖拽幽灵 `z-index: 240` 改为 `var(--z-context-menu)`。
4. **移动端三手势弹层与共享手势健壮性（M2 / M3 / M4 / L4 / L6）**：
   - `useDrawerSwipeGesture.ts` 与 `useSheetDragGesture.ts` 新增 `FLING_MAX_IDLE_MS = 90` / `SHEET_FLING_MAX_IDLE_MS = 90`，停顿超过 90ms 松手时将陈旧 fling 速度归零防误关。
   - `useDrawerSwipeGesture.ts` 新增 `shouldIgnoreStart` 钩子、拖动期 `cancelable` 事件 `preventDefault()`，并在命中关闭时保留当前位移交由离场过渡顺滑滑出（不瞬跳回 0）。
   - `MobileLeftDrawer.vue` 在二级详情态、可编辑/拖拽/滑块控件及可向左滚动容器上自动忽略整抽屉左滑关闭，补齐 `touch-action: pan-y`、横向安全区与 `@after-leave="resetDrawerSwipe"`；`MobileBottomSheet.vue` 隐私子页下 `v-backdrop-close` 对齐 `handleCloseOrBack`；`MobileEntityPreviewSheet.vue` 卸载对称补 `resetSwipe()`。
   - 三弹层统一复用 `restoreFocusSafely(previousFocus, { skipEditable: ui.isMobileViewport })` 并在跨弹层跳转至左抽屉编辑时跳过焦点回弹，防止移动端误唤起软键盘。
   - `mobileSheetShared.css`（及 `base.css`、`MobileBottomSheet`、`MobileEntityPreviewSheet`）统一加 `pk-` 前缀（`.pk-sheet-mask` / `.pk-sheet-panel` / `.pk-sheet-handle` / `.pk-sheet-head` / `.pk-sheet-body`）并补齐横向 `--pk-safe-left/right` 安全区。

---

## 三、静态守卫升级、新增运行时单测与全量校验

### 守卫与测试补强（M8 / M9）
- **`src/styles/scopedCssGuard.test.ts`**：改用 `import.meta.glob("../**/*.css")` 全量扫描所有样式表，并自动解析 `<style scoped src="...">` 外部文件内容纳入 `:global()`、`compileStyle` 与未定义 CSS 变量校验。
- **`src/styles/modalA11yGuard.test.ts`**：全面升级为基于 `vue/compiler-sfc` 模板 AST 遍历，根除正则遇 `=>` 截断与注释误报，新增 `AppDialogFrame` / `AppWorkflowShell` 单根检查与 `:escape-as-back` 转发断言。
- **`src/components/lobby/statsAndSettingsGuard.test.ts`**：将 `stripFineHoverBlocks` 升级为大括号嵌套深度扫描，扩充触屏 `:hover` 守卫覆盖至全部工具页、标准弹窗、搜索组件、移动端三手势弹层与共享样式表，并校验 `--z-toast` 与 `tryCloseTopDialog`。
- **新增与扩充运行时测试**（引入 `happy-dom` + `@vue/test-utils` 开发依赖并在 `vitest.config.ts` 启用 `@vitejs/plugin-vue`，组件交互测试按文件头 `// @vitest-environment happy-dom` 按需启用）：
  - `src/components/common/overlayShells.test.ts`（新增）：真实 DOM 挂载验证 `AppDialogFrame` 空/注释插槽不渲染底栏、`AppDialogPortal` Teleport 渲染、Tab 焦点环、双层嵌套 `Escape`/`tryCloseTopDialog` 栈顶隔离与 `closeDisabled` 禁关，以及 `AppWorkflowShell` `customBack` 路由至 `@back`。
  - `src/components/lobby/settings/SettingsTrashPage.test.ts`（新增）：真实 DOM 挂载验证清空/还原/彻底删除在异步忙碌期触发 `busy-change(true -> false)`、取消确认不锁返回、失败路径释放锁并报错以及卸载复位。
  - `src/utils/dialogStack.test.ts`：新增 `tryCloseTopDialog`、`subscribeDialogStack` 与 `restoreFocusSafely(..., { skipEditable: true })` 用例。
  - `src/stores/ui/useEditorPreferences.test.ts`：补齐空数组、全无效 ID、非数组 JSON 与损坏 JSON 负向用例。
  - `src/composables/useDrawerSwipeGesture.test.ts` & `useSheetDragGesture.test.ts`：补齐停顿 >90ms 陈旧 fling 防误触与 `shouldIgnoreStart` 过滤用例。

### 全量校验结果
- `npm run typecheck`：通过
- `$env:CI=''; npm run test`：55 个测试文件 / 337 条用例全部通过
- `npm run build`：通过（Vite 8 生产构建正常）

---

## 四、同步更新文档清单
- `docs/fix2.md`（新增：本审查修复记录）
- `docs/design.md`（补充 `dialogStack` 统一裁决硬件 `Escape` 与 Android 返回键、`AppDialogPortal` 完整进出场过渡与 `--z-toast` 层级约定）
- `docs/interfaces.md`（核心前端原语表补充 `AppDialogPortal`）
- `docs/changelog.md`（同步记录包 3 & 包 4 审查收口要点并索引 `docs/fix2.md`）

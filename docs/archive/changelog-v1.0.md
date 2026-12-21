# 变更记录归档：项目启动至 v1.0.1（2026-12-20 ~ 2026-12-21）

> 本文件归档自 `docs/changelog.md`，保留项目启动（Phase 0 ~ Phase 4）、v1.0.0 与 v1.0.1 阶段的历史演进与决策记录，日常开发无需加载。

---

## 2026-12-21 — v1.0.1：弹窗交互与导入缩进修复、隐藏本章剧情功能及双端图标统一

### 问题修复
- **弹窗误关闭修复**（`src/directives/backdropClose.ts`, `src/main.ts` 及全站 18 处弹窗/抽屉遮罩）：
  - 新增全局指令 `v-backdrop-close`，校验指针按下与松开均落在遮罩自身才关闭弹窗，避免在弹窗内划选复制文本拖出弹窗边界时误触发关闭；补充 5 项单元测试。
- **导入书籍首章/各章首行缩进丢失修复**（`src-tauri/src/transfer/mod.rs`）：
  - 将分章裁剪由 `str::trim()` 改为仅剥离章首/章尾空行（`trim_chapter_edge_blank_lines`）并剔除文件头 UTF-8 BOM，保留每章首段原有的全角空格缩进；补充 2 项 Rust 单元测试。

### 新增与优化
- **常用功能新增「隐藏本章剧情」**（`src/stores/ui.ts`, `RightAssistPanel.vue`, `MobileBottomSheet.vue`, `DesktopBookWorkspace.vue`, `MobileChapterEditorView.vue`）：
  - 新增持久化状态 `plotCardHidden` 与双端常用功能项 `plot`（支持在「自定义常用功能」中自由排序与显隐），可一键隐藏或恢复正文顶部的「本章剧情」栏。
- **Android 端图标与桌面端统一**（`src-tauri/icons/app-icon-android-{bg,fg}.svg`, `src-tauri/icons/icon-manifest.json`, `.github/workflows/release.yml`）：
  - 按 Android Adaptive Icon 规范拆分渐变背景层与折纸纸鸢前景层并重新生成全平台图标，在 Android CI 构建 `tauri android init` 后自动执行 `npx tauri icon src-tauri/icons/icon-manifest.json` 并同步圆形自适应图标配置，确保手机端图标与电脑端完全一致。

---

## 2026-12-21 — 版本定为 1.0.0、精简版本号配置与双端手动检查更新

### 变更摘要
- **版本统一与精简**（`src-tauri/tauri.conf.json`, `src-tauri/Cargo.toml`, `package.json`, `package-lock.json`, `src/api/tauri.ts`, `SettingsMePanel.vue`）：
  - 移除 `src-tauri/tauri.conf.json` 中的重复 `version` 字段，由 Tauri v2 自动继承 `src-tauri/Cargo.toml` 作为 `src-tauri/` 单一版本源；同步将应用首个正式版本定为 `1.0.0`。
- **双端应用内手动检查更新**（`src-tauri/src/update.rs`, `src-tauri/src/commands/mod.rs`, `src-tauri/src/error.rs`, `src-tauri/src/lib.rs`, `src/types/models.ts`, `src/api/tauri.ts`, `SettingsMePanel.vue`）：
  - 新增 `check_app_update` 与 `open_external_url` IPC 命令（累计 59 个命令）：在独立后台线程请求 GitHub Releases 最新版本接口，按 SemVer 比较版本并自动匹配当前平台（Windows `.exe`/`.msi`、Android `arm64`/通用 `.apk`）安装包链接，补齐 2 项 Rust 单元测试（累计 16 项）。
  - 在「我的 → 关于」页新增「版本更新」卡片，支持手动点击检查更新、展示新版本更新日志、直接下载/打开发布页与一键复制下载链接，并对尚未发布线上版本（HTTP 404）与接口限流提供友好提示。
- **双端 GitHub Release 流水线**（`.github/workflows/release.yml`, `README.md`）：
  - 将原单端 `.github/workflows/android-apk.yml` 升级合并为统一双端流水线 `.github/workflows/release.yml`：前置 `verify` 校验版本号一致性（`Cargo.toml` == `package.json` == `v*` Tag）与前端类型检查/单测/构建；并行执行 `build-windows`（Rust 单测 + NSIS/MSI 打包，规范英文文件名防 GitHub 过滤中文）与 `build-android`（SDK/NDK + Keystore 签名/调试降级打包）；最后由 `publish-release` 统一生成 `SHA256SUMS.txt` 并原子发布 GitHub Release（自动识别 `-rc`/`-beta` 为预发布）。

---

## 2026-12-21 — 全面交互体验打磨、真实首行缩进、标签分组、多总纲与查找替换重构

### 破坏性 Schema 与废弃项清理
- **移除设定固定分类 `EntityCategory` / `EntityCard.category`**（`src-tauri/src/models/entity.rs`, `src/types/models.ts`）：开发阶段直接清理旧分类枚举与字段，升级为 17 种内置 Lucide 图标（`EntityCard.icon`）+ 4 种高亮色标 + 自定义标签分组模式。
- **移除单总纲旧变体 `OutlineScope::Book`（无参单元变体）**（`src-tauri/src/models/book.rs`, `src-tauri/src/storage/outline.rs`）：升级为 `OutlineScope::Book { outlineId }`，配合 `BookMeta.bookOutlines` 支持单书创建、重命名与删除多份独立总纲（落盘为 `outlines/book_<outlineId>.md`，自动纳入 WebDAV 白名单同步）。
- **移除正文 CSS 视觉 `text-indent: 2em`**（`src/styles/tokens.css`, `src/editor/novelLayout.ts`, `src/stores/ui.ts`）：全面切换为真实全角空格（`\u3000\u3000`）智能首行缩进。
- **删除临时评审文件**：清理已完成落地的 `docs/修改意见.md`、`docs/查找.png`、`docs/替换.png`。

### 核心新增与体验优化
- **品牌图标、英文安装路径与离线高清晰字体**：
  - 全平台图标更新为圆角极简折纸纸鸢（`src-tauri/icons/app-icon.svg`，`src/assets/app-icon.svg`），Android 自适应图标背景同步为 `#4F46E5`。
  - 新增自定义 NSIS 模板 `src-tauri/windows/installer.nsi`（`!define INSTALLDIRNAME "Paperkite"`），实现应用展示名与快捷方式保持「纸鸢」、安装路径使用 `%LOCALAPPDATA%\Paperkite`。
  - 离线打包 `lxgw-wenkai-screen-webfont`（`.woff2` Unicode 切片），显著提升霞鹜文楷屏幕显示清晰度。
- **真实首行缩进与一键排版**（`src/editor/novelFormatting.ts`, `src/editor/createEditor.ts`, `src/components/NovelEditor.vue`, `RightAssistPanel.vue`, `MobileBottomSheet.vue`）：
  - 空章聚焦、回车换行、多行粘贴自动智能插入 `\u3000\u3000` 并支持智能退格，不擅自改动既有旧章文本；右侧常用工具与手机底抽屉新增「一键排版」（可 `Ctrl+Z` 撤销）；验证导出与一键复制不重复缩进。
- **「我的」页面三级导航与三主题平等单选**（`SettingsMePanel.vue`, `AuthorProfileModal.vue`, `ui.ts`）：
  - 顶部名片拆出独立「编辑资料」弹窗；一级菜单收敛为「WebDAV 云同步 / 回收站 / 设置 / 关于」，二级「设置」收敛为「外观与主题 / 编辑器与排版 / 目录自动编号 / 本地存储」；纯白/暖纸/暗黑三主题改为直接点击切换的平等单选项。
- **全局自定义弹窗、右键菜单与标签栏滚动**（`dialog.ts`, `AppConfirmDialog.vue`, `contextMenu.ts`, `AppContextMenu.vue`, `editorContextMenu.ts`, `DesktopTopBar.vue`, `DesktopBookWorkspace.vue`）：
  - 全站 0 处原生 `window.confirm/alert/prompt`，拦截浏览器默认右键菜单；输入框/编辑器提供剪切/复制/粘贴/全选，书籍与文档标签栏支持左右滚动按钮、滚轮横滚、中键关闭与关闭当前/其他/全部菜单。
- **统一新建弹窗、标签分组模式、多总纲与全书查找替换**：
  - 新增 `CreateItemModal.vue` 统一新建分卷、章节（含选卷与动态编号）、总纲与笔记；新增 `TagManagerModal.vue` 支持设定与笔记标签排序持久化（`entityTagOrder` / `noteTagOrder`）与跨条目删标；标签与别名严格按中文顿号 `、` 分隔且不显示 `#`，所有分类/分组标签栏统一 `flex-wrap: wrap` 纵向扩展不左右滚动。
  - 设定卡详情页补齐带边框主设定名、默认单空行摘要字段、默认 Markdown 渲染预览与自动增高编辑区，以及独立懒加载【全书出场章节】二级子页（`EntityAppearancesView.vue`）。
  - 大纲侧栏改为 `总纲 / 卷纲 / 章纲` 三分栏切换，新增 `create_book_outline`、`update_book_outline`、`delete_book_outline` IPC（累计 57 个命令），独立大纲编辑器接入 `NovelEditor(variant="outline")` 原生支持词库高亮与悬浮卡。
  - 重构 `BookSearchSidebar.vue` 与 Rust `search/mod.rs`：全量单次搜索前端即时切分标签、可折叠文档卡片逐行高亮命中（含章节标题与副标题）、右上角浮层控制区分大小写、一键切换替换栏并支持按分类/单文档勾选批量替换（`targetIds`）。

### 补充打磨与问题修复
- **文案无冗余举例与严格脱敏规范**（`AGENTS.md`, `EntityTabEditor.vue`, `CreateItemModal.vue`, `TransferModal.vue`, `DesktopBookWorkspace.vue`, `MobileChapterEditorView.vue`, 测试与 `docs/design.md`）：
  - 将「界面文案优先功能描述不冗余举例、示例数据彻底脱敏」正式写入 `AGENTS.md` 核心原则；清理全仓库输入占位符中的具体举例与测试/文档中的非中性词；移除章节「本章剧情」中「已关联细纲」提示；创建/导入章节所属分卷的无卷选项更名为「无」。
- **新建书籍行为调整**（`src-tauri/src/storage/workspace.rs`, `BookshelfPanel.vue`, `workspace.ts`）：
  - 后端 `create_book` 不再自动生成默认「第一卷」与「第一章」；前端新建书籍后仅刷新书架与提示，不再自动打开进入编辑工作区。
- **段间空行、默认间距调优与空章缩进选区修复**（`src/editor/novelFormatting.ts`, `src/stores/ui.ts`, `src/styles/tokens.css`, `NovelEditor.vue`, `RightAssistPanel.vue`, `MobileBottomSheet.vue`, `SettingsMePanel.vue`）：
  - 新增「段间空行」编辑设置（默认开启），回车、多行粘贴、智能退格与「一键排版」均统一遵循「首行缩进 + 段间空行」配置；将默认行距调整为 `1.75`、默认段距调整为 `0.1em`（滑块支持 `0 ~ 2.0em`，含旧配置版本化平滑迁移），贴合段间空行视觉节奏。
  - 修复空白章节点击聚焦触发自动缩进时同时选中两格全角空格、导致首字覆盖缩进的选区竞态缺陷（`mousedown` 阻止原生选区覆写 + `focus` 帧级选区校验）。
- **常用功能自定义、拖动排序与导入导出图标统一**（`src/stores/ui.ts`, `src/composables/useListDragReorder.ts`, `QuickToolsConfigModal.vue`, `TagManagerModal.vue`, `TransferModal.vue`, `DesktopBookWorkspace.vue`, `RightAssistPanel.vue`, `MobileBottomSheet.vue`, `MobileBookHubView.vue`）：
  - 新增独立配置弹窗，双端「常用功能」均支持勾选显示/隐藏、拖动排序/按钮微调与一键恢复默认并持久化存储；抽出通用平铺列表指针拖动排序引擎 `useListDragReorder.ts`（兼容桌面鼠标与手机触摸把手拖动），同时接入「标签管理」与「自定义常用功能」。
  - 统一全站导入与导出图标方向语义：导入统一为向下箭头（`Download`，与主界面「导入书籍」一致），导出统一为向上箭头（`Upload`，与导入方向相反），双功能复合入口使用双向箭头（`ArrowLeftRight`）。

---

## 2026-12-21 — 工程质量加固、前端热点模块重构与 Windows 正式安装包打包

### 自动化测试护栏
- **前端引入 Vitest 5**（`vitest.config.ts`, `package.json`）：新增 `npm test` / `npm run test:watch` 脚本（使用 `forks` 进程池兼容 Node 22/26），补齐 **18 项**核心纯逻辑单测（`entityMatcher`、`createEditor`、`diff`、`numbering`、`useWorkspaceTabs`）。
- **Rust 后端单测扩展至 14 项**（`src-tauri/src/sync/engine.rs`, `src-tauri/src/sync/mod.rs`, `src-tauri/src/storage/snapshot.rs`）：新增同步白名单与防穿越、三路合并、删改并发保护及快照轮转测试。

### 前端热点模块单一职责重构与依赖清理
- **目录侧栏拆解**（`src/components/CatalogSidebar.vue` 1,786 行 → 1,021 行）：抽出 `useCatalogDrag.ts`、`CatalogNumberingPopover.vue`、`CatalogRenumberModal.vue`、`CatalogContextMenu.vue`。
- **Workspace Store 领域模块化**（`src/stores/workspace.ts` 1,411 行 → 569 行）：拆分为 `useWorkspaceTabs.ts`、`useChapterDraft.ts`、`useCatalogActions.ts`、`useBookContentActions.ts`。
- **应用根外壳精简**（`src/App.vue` 1,059 行 → 598 行）：抽出 `useAppBackNavigation.ts`、`DesktopTopBar.vue` 与 `DesktopStatusBar.vue`。
- **图标库迁移（废弃清理）**：全量将 `lucide-vue-next` 替换为 `@lucide/vue` 并卸载旧包。

### Windows 正式安装包打包
- 完善 `src-tauri/tauri.conf.json` Windows 打包元数据（中文 NSIS + LZMA + 当前用户模式 + 中文 WiX），首次产出本地 Release 安装包验证。

---

## 2026-12-21 — Android 端三级架构重构、窄屏布局根治、原生返回与全套动效打磨

- **窄屏横向溢出根治**：为 `.surface-body` 与直属子视图补齐宽度约束，编辑器版心改为 `min(100%, var(--editor-max-width))`。
- **双端组件彻底分流与进书逻辑拆分**：按 `< 768px` 分流为 `DesktopBookWorkspace` 与 `MobileBookWorkspace`（`MobileBookHubView` + `MobileChapterEditorView`）；桌面端记忆标签但不默认开首章，移动端进书一律先入书籍信息页。
- **Android 原生系统返回键修复**：新增独立本地 Tauri v2 插件 `tauri-plugin-paperkite-android-nav`，经 `OnBackPressedDispatcher` 桥接 `window.__paperkiteHandleBack()` 实现逐级返回拦截。
- **全套原生流畅动效体系**：落地推拉页面切换、左右/底抽屉、弹窗缩放与微交互动效。
- **默认设置、品牌与提示词全量脱敏**：统一双端名称为「纸鸢」、默认作者名为「作者」、默认空白书架，清理全项目输入提示举例。

---

## 2026-12-21 — Phase 4 完成：Android 移动端界面适配、原生 Keystore 插件与云端 APK 打包

- 落地移动端大厅、书籍写作区、屏内右滑左抽屉、`MobilePunctuationBar`、`MobileEntityPreviewSheet`、`MobileBottomSheet`、竖屏 Diff 与移动端 `save_export_file` 导出。
- 新增本地 Android 插件 `tauri-plugin-paperkite-keystore`（`AndroidKeyStore` AES-256-GCM 加密存储 WebDAV 凭证）。
- 搭建 GitHub Actions 云端 APK 构建流水线并加固 `.gitignore`。

---

## 2026-12-20 — Phase 3 完成：桌面端全新界面样式重构与后端能力补齐

- 新增「护眼暖纸 (`paper`)」主题与昼夜记忆切换。
- 新增作者资料、书籍封面、手动排序、全库搜索、工作区统计与打开本地目录 8 个 IPC（累计 53 个），并将头像/封面纳入 WebDAV 同步白名单。
- 落地大厅 + 多文档同级多标签工作台、目录指针拖拽排序与自动按序编号系统（`src/utils/numbering.ts`）；收口前端全局笔记入口并移除 6 个 Phase 1 旧壳文件。

---

## 2026-12-20 — Phase 2 完成：全自动增量 WebDAV 同步引擎与左右 Diff 冲突合并

- 落地 `WebDavProvider`、系统凭证库 `keyring`、基于 `sync-manifest.json` 的三路增量同步引擎、`book.json`/`workspace.json`/`daily-stats.json` 字段级合并、`.conflict.*` 冲突落盘与左右 Diff 合并弹窗（`ConflictMergeModal.vue`）。
- 同步修复 `OutlineScope` / `ExportScope` 驼峰反序列化与空白章点击聚焦问题。

---

## 2026-12-20 — 桌面端目标界面样式定型与路线图调整

- 确立双视图桌面工作台规范、取消全局笔记概念并将 UI 术语「实体」统一更名为「设定 / 本章出场设定」。

---

## 2026-12-20 — Phase 1 完成：Windows 端完整本地写作闭环与一体化自定义标题栏

- 落地无边框自定义标题栏、书卷章管理、原子存盘、自动增量快照、软删除回收站、Aho-Corasick 词库高亮悬浮卡、三级大纲、设定集、独立笔记、全局搜索替换与 TXT/Markdown 导入导出（38 个 IPC）。

---

## 2026-12-20 — Phase 0 与项目启动：工程骨架与关键架构决策（ADR）

- 确立 `Tauri v2 + Vue 3 (TS) + CodeMirror 6 + Rust` 技术栈、极致纯文本 + 动态装饰层高亮模型、内置增量 WebDAV 清单同步协议与「永不静默覆盖 + 原子存盘 + 快照 + 回收站」防丢稿原则。
- 初始化双端工程脚手架、6 组 `schemaVersion: 1` 数据模型与文档协作体系。

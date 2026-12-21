# 变更与决策记录 (Changelog)

> 按时间倒序记录项目的重要功能实现、架构调整、接口演进及废弃原因。篇幅过长时可将较早阶段记录归档至 `docs/archive/`。

---

## 2026-12-21 — v1.1.0：双端体验修复、应用内自动更新、运行日志与全局悬停提示

### 缺陷修复
- **全局结构化错误渲染修复**（`src/utils/error.ts`, `src/utils/error.test.ts` 及全站 18 处调用点）：新增统一 `formatErrorMessage` 提取 Rust `{ code, message }`、`Error`、嵌套 `cause` 与普通对象，杜绝 WebDAV 同步等场景渲染为 `[object Object]`。
- **移动端弹窗安全区修复与「导入与导出」拆分**（`TransferModal.vue`, `TrashModal.vue`, `SnapshotModal.vue`, `ConflictMergeModal.vue`）：修正四处 `.modal-backdrop` 笔误为 `.modal-mask` 并补齐顶部/底部 `safe-area-inset` 适配；彻底移除 `TransferModal` 中的「单章一键复制」页签，仅保留「导出 TXT / MD」与「导入稿件」两页签。
- **移动端目录长按拖拽与右键菜单冲突修复**（`CatalogSidebar.vue`, `useCatalogDrag.ts`, `Entity/Note/OutlineListSidebar.vue`）：移动端禁用长按触发右键菜单（统一走右侧 `⋮` 按钮）、增加 `-webkit-touch-callout: none` 并在激活拖拽后以非被动 `touchmove` 拦截滚动穿透，同时增强嵌入式目录外层滚动容器自动滚屏。
- **Android WebView 触控按压高亮修复**（`src/styles/base.css`）：全局关闭 `-webkit-tap-highlight-color`，将 `:focus-visible` 外框限定在精细指针设备（`@media (hover: hover) and (pointer: fine)`），在触控端统一提供柔和浅底色按压反馈。
- **移动端左抽屉章纲标题一致化**（`MobileChapterEditorView.vue`）：修复点击章纲跳转后左抽屉标题显示「细纲」的问题，统一为「章纲 · 章节名」。
- **桌面端图标悬停提示稳定化与关闭按钮 `title` 补齐**（`src/components/common/AppTooltip.vue`, `src/utils/tooltipPosition.ts`, `src/utils/tooltipPosition.test.ts`, `src/styles/tokens.css`, `src/App.vue` 及 10 个弹窗组件）：新增全局轻量自定义 Tooltip 浮层组件（绕开 Windows WebView2 无边框窗口下原生 `title` 偶发不弹出、点击切换状态后不刷新及禁用按钮无提示问题；支持三套主题配色、智能视口避让、连续浏览加速、动态 `:title` 实时同步与移动端自动屏蔽），并补齐 12 处弹窗/浮层关闭按钮的 `title="关闭"`；补充 5 项定位单元测试。

### 新增与优化
- **Windows 无缝覆盖更新与应用内一键下载安装**（`src-tauri/windows/installer.nsi`, `src-tauri/src/update.rs`, `commands/mod.rs`, `SettingsMePanel.vue`, `.github/workflows/release.yml`）：移除 NSIS `PageReinstall` 卸载提示页，自动复用注册表原安装路径覆盖更新；新增 `download_and_install_update` IPC 校验 GitHub 官方源流式下载 `.exe` 并推送 `update-download-progress` 进度，下载完成自动落盘并拉起 `/P /UPDATE /R` 无感覆盖重启；Android CI 阶段显式打印与校验递增 `versionCode`。
- **书架菜单统一、安卓书籍页瘦身与移动端目录菜单化**（`contextMenu.ts`, `AppContextMenu.vue`, `BookshelfPanel.vue`, `MobileBookHubView.vue`, `CatalogSidebar.vue`）：扩展全局浮层菜单支持按按钮锚点定位与切换；统一书架右键与右上角 `⋯` 菜单项；移除安卓书籍信息页无用的「连载中」标签；移动端目录头部保留「新建章节」，其余操作收拢至图标+文字菜单。
- **章纲更名、置顶切换、标题随正文滚动与右侧栏精简**（`ui.ts`, `novelLayout.ts`, `NovelEditor.vue`, `DesktopBookWorkspace.vue`, `MobileChapterEditorView.vue`, `RightAssistPanel.vue`, `MobileBottomSheet.vue`）：双端正文重构为统一纵向滚动流，标题始终随正文滚动；「本章剧情」更名为「章纲」，常用功能更名为「章纲」（激活状态显示章纲、关闭状态隐藏章纲），新增图钉按钮持久化切换 `plotCardPinned`（未置顶为无底色 `PinOff`、置顶为激活底色 `Pin` 并 `sticky` 吸附顶部）；移除桌面端右侧栏底部「收起右侧栏」按钮。
- **双端防膨胀运行日志系统与根目录调试入口**（`src-tauri/src/logging.rs`, `error.rs`, `commands/mod.rs`, `lib.rs`, `src/utils/logger.ts`, `src/main.ts`, `workspace.ts`, `SettingsMePanel.vue`, `dev.bat`）：新增独立滚动日志模块（`<appDataDir>/logs/paperkite.log*`，单文件 `1 MiB` × 最多 4 份硬上限 `4 MiB`，单条字符截断 + 10 秒重复报错自动合并抑制，独立于工作区不参与 WebDAV 同步），自动记录 Rust Panic、全部 IPC 返回错误、Vue/Window/Promise 未捕获异常及前端错误提示；新增 `write_client_log`、`get_log_info`、`clear_logs`、`open_logs_folder` IPC（累计 66 个命令）并在「我的 → 设置 → 本地存储」提供日志占用展示、桌面打开目录与清空入口；根目录补充 `dev.bat` 一键调试启动脚本。
- **自定义快捷标点长按拖拽排序**（`src/utils/chipReorder.ts`, `src/utils/chipReorder.test.ts`, `MobilePunctuationBar.vue`）：支持移动端长按与桌面指针拖动调整快捷标点顺序。
- **新建书籍默认空总纲**（`src-tauri/src/storage/workspace.rs`, `src-tauri/src/lib.rs`）：`create_book` 不再自动生成「主线总纲」，初始化为空数组。
- **回收站自动清理时长配置**（`src-tauri/src/storage/trash.rs`, `storage/mod.rs`, `commands/mod.rs`, `lib.rs`, `TrashModal.vue`, `workspace.ts`, `useBookContentActions.ts`）：新增 `.paperkite/trash-config.json` 与 `get_trash_config` / `set_trash_config` IPC（累计 62 个命令），支持 7/15/30/90 天或永不清理（默认 30 天），启动与打开回收站自动清理超期项，界面展示剩余天数并在缩短时长涉及立即删除时弹窗确认。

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

### 验证结果
- 前端 `npm run typecheck`、`npm run test`（8 文件 **31/31 通过**）、`npm run build` 全部通过。
- 后端 `cargo test` **14/14 单元测试与集成测试通过**。

---

## 2026-12-21 — 工程质量加固、前端热点模块重构与 Windows 正式安装包打包

### 自动化测试护栏
- **前端引入 Vitest 5**（`vitest.config.ts`, `package.json`）：新增 `npm test` / `npm run test:watch` 脚本（使用 `forks` 进程池兼容 Node 22/26），补齐 **18 项**核心纯逻辑单测：
  - `src/editor/entityMatcher.test.ts`：Aho-Corasick 词库匹配、禁用项跳过、最长+最左重叠消歧、偏移量与色标归一化、出场计数。
  - `src/editor/createEditor.test.ts`：中文小说字数统计（过滤空白与全角空格）。
  - `src/utils/diff.test.ts`：CRLF 归一化、LCS 行级 Diff、左右冲突对照块与大章节线性降级。
  - `src/utils/numbering.test.ts`：中文数字互转、卷章序号提取、防撞号递推、楔子/番外/幕间归位排序与全书/分卷双模式重编号预览。
  - `src/stores/workspace/useWorkspaceTabs.test.ts`：大纲 Scope Key 映射、多文档标签打开/替换/改名/裁剪/关闭流转。
- **Rust 后端单测扩展至 14 项**（`src-tauri/src/sync/engine.rs`, `src-tauri/src/sync/mod.rs`, `src-tauri/src/storage/snapshot.rs`）：
  - 新增同步路径白名单与防穿越校验测试、`book.json` 并发三路合并（含删除卷章节降级无卷）测试、`workspace.json` 与 `daily-stats.json` 合并测试、删改并发安全保留测试，以及快照节流/50份轮转/恢复前 `before_restore` 兜底快照测试。

### 前端热点模块单一职责重构与依赖清理
- **目录侧栏拆解**（`src/components/CatalogSidebar.vue` 1,786 行 → 1,021 行）：抽出指针拖拽与边缘自动滚动引擎 `src/composables/useCatalogDrag.ts`，以及独立组件 `CatalogNumberingPopover.vue`、`CatalogRenumberModal.vue`、`CatalogContextMenu.vue`。
- **Workspace Store 领域模块化**（`src/stores/workspace.ts` 1,411 行 → 569 行）：保持 `useWorkspaceStore()` 公开契约 100% 兼容，内部拆分为 `useWorkspaceTabs.ts`、`useChapterDraft.ts`、`useCatalogActions.ts`、`useBookContentActions.ts` 四个子模块，并顺带修复 `createChapter` 未返回新建章节对象导致移动端新建章后无法自动进入写作页的问题。
- **应用根外壳精简**（`src/App.vue` 1,059 行 → 598 行）：抽出移动返回键桥接与历史哨兵 `src/composables/useAppBackNavigation.ts`，以及 `src/components/shell/DesktopTopBar.vue` 与 `DesktopStatusBar.vue`。
- **图标库迁移（废弃清理）**：全量将 33 个文件中的 `lucide-vue-next` 替换为官方新包 `@lucide/vue` 并卸载旧包，消除安装废弃警告。

### Windows 正式安装包打包
- 完善 `src-tauri/tauri.conf.json` Windows 打包元数据（出版商、应用分类、简介、版权、WebView2 引导、简体中文 NSIS 安装向导 + LZMA 压缩 + 当前用户安装模式 + 简体中文 WiX 配置），新增 `npm run tauri:build:win` 快捷脚本。
- 完成本地 Release 正式编译并成功产出 `src-tauri/target/release/bundle/nsis/纸鸢_0.1.0_x64-setup.exe`（2.52 MiB）与 `src-tauri/target/release/bundle/msi/纸鸢_0.1.0_x64_zh-CN.msi`（3.30 MiB）。

### 验证结果
- 前端 `npm run typecheck`、`npm test`（5 文件 **18/18 通过**）、`npm run build` 全部零错误通过。
- 后端 `cargo test --lib` 全部 **14/14 单元测试通过**；`npm run tauri build` 双格式 Windows 安装包完整构建成功。

---

## 2026-12-21 — Android 端三级架构重构、窄屏布局根治、原生返回与全套动效打磨

### 新增与改造实现
- **窄屏横向溢出根治**（`src/App.vue`, `src/styles/base.css`, `src/editor/novelLayout.ts`, `src/views/LobbyView.vue`, `src/components/mobile/MobilePunctuationBar.vue` 等）：
  - 为 `.surface-body` 与其全部直属子视图补齐 `width: 100%; max-width: 100%; min-width: 0;`，并将编辑器 `.cm-content` 与标题头部改为 `min(100%, var(--editor-max-width))`，彻底解决手机端底部标点栏及版心宽度把整页撑宽、导致右侧按钮与标题被裁切的问题；同步优化设定/大纲/笔记/设置等页面窄屏内边距与字段宽度。
- **双端组件彻底分流与进书逻辑拆分**（`src/views/BookWorkspaceView.vue`, `src/views/desktop/DesktopBookWorkspace.vue`, `src/views/mobile/*`, `src/stores/{ui,workspace}.ts`）：
  - 将书籍工作区拆分为独立的桌面端与移动端视图架构（按 `< 768px` 切换，共享 Pinia Store）。
  - **桌面端**：保留已打开标签的状态记忆，但无记忆时点进书籍不再默认自动打开第一章。
  - **移动端**：不保存书籍打开的章节状态、不默认打开第一章，点击书籍一律先进入独立的**书籍信息页（`MobileBookHubView.vue`）**——上方紧凑横卡展示封面（可点换图）、书名、连载状态、总字数、章节数与可展开简介，下方直接衔接嵌入式目录树随整页自然滚动，底部固定四栏导航【书籍、设定、大纲、笔记】；点击章节推入全屏写作页（`MobileChapterEditorView.vue`，保留安卓专属屏内右滑左抽屉，不额外加按钮），点击设定/大纲/笔记或顶栏书内查找推入独立全屏编辑/搜索页。
- **Android 原生系统返回键修复**（`src-tauri/plugins/paperkite-android-nav/`, `src-tauri/src/lib.rs`, `src/App.vue`, `src/views/mobile/MobileBookWorkspace.vue`）：
  - 新增职责单一的独立本地 Tauri v2 插件 `tauri-plugin-paperkite-android-nav`（`PaperkiteAndroidNavPlugin.kt` 在 `load(webView)` 中向宿主 `ComponentActivity.onBackPressedDispatcher` 注册回调），桥接前端 `window.__paperkiteHandleBack()` 按「弹窗 → 浮层/底抽屉/左抽屉 → 全屏写作/详情/搜索页 → 书籍信息页 → 书架大厅（含切回书籍栏）→ 退出」逐级返回，解决从书籍界面按系统返回键直接退出桌面的问题。
- **全套原生流畅动效体系**（`src/styles/base.css` 及各视图/弹窗组件）：
  - 新增 250–270ms 缓出带背景微视差的页面前进/退回推拉动画（进出书籍、进出章节与详情页）、左抽屉侧滑（含抽屉内列表↔详情切换）、底抽屉与设定预览底抽屉升降、全应用弹窗缩放淡入、底部导航切换淡入、本章剧情折叠展开、悬浮设定胶囊与 Toast 弹出及按钮/卡片按压回弹微交互。
- **默认设置、品牌与提示词全量脱敏**（`src-tauri/src/storage/workspace.rs`, `src-tauri/tauri.conf.json`, `index.html`, `src-tauri/icons/*`, `src/views/LobbyView.vue`, `src/components/**/*`）：
  - 大厅与书籍信息页左上角去掉「纸鸢」字样，直接显示当前栏名称。
  - 默认作者名由「纸鸢作者」改为「作者」，无图默认头像统一显示【作】字；移除后端首次启动自动创建《纸鸢记》示例书逻辑，全新安装保持空白书架，并同步更新 Rust 集成/同步单测。
  - 全面清理全项目输入提示词中的具体举例，统一改为直白的纯功能描述。
  - Windows 与 Android 双端软件名统一改为「纸鸢」，并基于新中式素纸墨韵风格（暖白宣纸折纸暗纹底 + 深靛墨韵艺术「鸢」字与写意纸鸢尾线）重新生成全平台图标及 Android 自适应图标（背景色同步调整为 `#F8F4EC`）。

---

## 2026-12-21 — Phase 4 完成：Android 移动端界面适配、原生 Keystore 插件与云端 APK 打包

### 新增与改造实现
- **双端响应式外壳与大厅移动端界面**（`src/stores/ui.ts`, `src/App.vue`, `src/views/LobbyView.vue`, `src/components/lobby/*`）：
  - 基于 `< 768px` 视口断点启用手机专属布局（平板与横屏宽屏自然沿用桌面多栏布局，零重复维护）；同步将桌面与移动端大厅导航名称统一为「书籍 / 数据 / 我的」。
  - 手机端隐藏桌面无边框多书顶栏与底栏；大厅改为极简顶栏（品牌/页名 + 全局搜索 + 昼夜切换 + 绕圈同步）与底部固定 3 栏导航（适配安全区）；书架适配双列触摸网格并常显卡片菜单，Android 端隐藏「打开文件夹」按钮。
  - 在 `App.vue` 统一接入移动端返回键逐级收起栈（模态窗 → 设定预览底抽屉 → 工具底抽屉 → 左抽屉二级页 → 左抽屉 → 大厅）。
- **手机端书籍创作工作区、双抽屉、标点栏与设定胶囊**（`src/views/BookWorkspaceView.vue`, `src/components/mobile/*`, `src/editor/createEditor.ts`, `src/components/NovelEditor.vue`）：
  - 扩展 CodeMirror 6 封装暴露 `undo()`、`redo()`、`canUndo()`、`canRedo()` 与 `historyChange` 事件，支撑手机进书极简顶栏 `[←] 章节标题与字数 [↶] [↷] [↻ 同步]`。
  - 手机主画布始终专注当前小说章节；支持屏内非边缘区域（`startX > 36px`）向右滑唤出左抽屉（避开 Android 全面屏边缘返回与纵向滚动），左抽屉顶部切换「章节 / 设定 / 大纲 / 笔记 / 查找」，点选设定/大纲/笔记直接在左抽屉内部推入二级详情页编辑（`EntityTabEditor` / `OutlineTabEditor` / `NoteTabEditor`），支持左滑、点遮罩与返回键关闭。
  - 新增 `MobilePunctuationBar.vue`：借助 `visualViewport` 贴合软键盘顶部（收起时贴底），支持横向滑动、成对符号光标自动居中与自定义常用标点持久化；光标命中高亮设定词时在其上方浮现不抢焦点的轻巧胶囊，点按滑出 `MobileEntityPreviewSheet.vue` 底部半屏预览抽屉（支持一键直达左抽屉二级编辑页）；右侧固定按钮唤出 `MobileBottomSheet.vue`（下拉把手滑动/遮罩/返回键关闭，含「常用：2×2 码字数据+工具 / 出场 / 外观」三页签）。
- **触屏目录、竖屏 Diff 与 Android 导出适配**（`src/components/CatalogSidebar.vue`, `ConflictMergeModal.vue`, `TransferModal.vue`, `SnapshotModal.vue`, `GlobalSearchModal.vue`, `TrashModal.vue`）：
  - 目录树在触屏端提高拖拽长按阈值防止列表滚动误触，并为每条卷/章增加 `⋮` 触屏菜单（重命名、卷内新建章、上移/下移、跨卷移动、删除）。
  - 冲突合并视图竖屏自动切换为上下对照块布局；所有弹窗小屏全屏化；新增后端 `save_export_file`（累计 54 个 IPC 命令）并在导出窗增加「复制全文」与移动端本地 `exports/` 原子落盘，规避 Android WebView 下载限制。
- **原生 Android Keystore 安全凭证插件**（`src-tauri/plugins/paperkite-keystore/`, `src-tauri/src/sync/credentials.rs`, `src-tauri/src/lib.rs`, `src-tauri/Cargo.toml`）：
  - 新增本地 Tauri v2 Android 插件 `tauri-plugin-paperkite-keystore`（Kotlin `PaperkiteKeystorePlugin.kt` 基于 `AndroidKeyStore` AES-256-GCM 加密写入私有 `SharedPreferences`），无缝接入 `SystemCredentialStore`，确保 Android 端 WebDAV 密码系统级加密隔离、绝不落盘工作区或上传云端。
- **GitHub Actions 云端 APK 打包流水线与 Git 托管准备**（`.github/workflows/android-apk.yml`, `.gitignore`, `README.md`）：
  - 搭建 Ubuntu 24.04 云端构建流水线（JDK 17 + Android SDK/NDK + Rust Android targets + `tauri android init --ci` + 自动注入 `allowBackup="false"` 与 `adjustResize` + 正式 Keystore 签名与无密钥调试包自动降级兜底 + Artifact/Release 上传）。
  - 加固 `.gitignore` 严格排除 `*.jks`、`*.keystore`、`keystore.properties` 与 `src-tauri/gen/android/`。

### 验证结果
- 前端 `npm run typecheck` 与 `npm run build` 零错误通过。
- 后端 `cargo check`（主 crate + `tauri-plugin-paperkite-keystore` 插件 crate）零警告通过，`cargo test --lib` 全部 **9/9 单元测试通过**。

---

## 2026-12-20 — Phase 3 完成：桌面端全新界面样式重构与后端能力补齐

### 新增与重构实现
- **三预设主题与昼夜记忆系统**（`src/styles/tokens.css`, `src/stores/ui.ts`）：
  - 在「极简纯白 (`light`)」与「深灰暗黑 (`dark`)」之外新增「护眼暖纸 (`paper`)」白天主题，顶栏昼夜按钮按「上次选用白天主题 ⇄ 深灰暗黑」记忆切换。
- **后端支撑接口与 WebDAV 白名单扩展**（`src-tauri/src/`）：
  - 扩展 `BookSummary`（向后兼容 `order`, `totalWords`, `coverPath`）、`DailyStatsEntry`（`activeSeconds`）、`AppInfo`（`workspacePath`），新增 `AuthorProfile` / `WorkspaceStatsOverview` / `WorkspaceSearchMatch`。
  - 新增 8 个 IPC 命令（累计 53 个）：`get_author_profile`、`save_author_profile`、`set_book_cover`、`read_asset_data_url`、`reorder_books`、`search_workspace`、`get_workspace_stats`、`open_workspace_folder`。
  - 将 `profile.json`、`assets/avatar.*` 与 `books/<bookId>/cover.*` 纳入 `src-tauri/src/sync/engine.rs` WebDAV 增量同步白名单，并同步完善 `merge_workspace_index` 与 `merge_daily_stats`。
- **全局无边框外框与视图一（主界面 / 大厅）**（`src/App.vue`, `src/views/LobbyView.vue`, `src/components/lobby/*`, `src/components/GlobalSearchModal.vue`）：
  - 顶栏左为「首页按钮 + 多书籍标签页（无 `+` 号）」，顶栏右收敛为「全库全局搜索 / 昼夜切换 / 本地作者头像 / 窗口控制」四项常驻功能；底栏极简呈现左「WebDAV 同步状态与最近时间」、右「字数 + 存盘状态」。
  - 大厅左侧固定四项导航「用户头像和用户名、书籍、码字数据、我的」；书架支持 Canvas 轻压缩自定义封面图、导入 TXT 直接建书、手动/最近更新排序（去分组与搜索框）；码字数据落地最小实用集；「我的」集成资料、WebDAV 同步、主题与默认排版、工作区目录与回收站。
- **视图二（多文档标签书籍创作工作区）**（`src/views/BookWorkspaceView.vue`, `src/components/workspace/*`, `src/editor/*`）：
  - 实现最左竖向功能条（章节/设定/大纲/笔记/查找 + 导出/回收）+ 次左联动面板 + 中间统一多文档标签栏（章节/设定卡/三级大纲/本书笔记同级开 Tab）。
  - 扩展 `NovelEditor` 新增 `compact` 紧凑模式：正文区移除顶部格式工具栏，居中标题下方内嵌可折叠 **「本章剧情」** 卡片，双向同步单章细纲（`outlines/chap_<chapterId>.md`）并原生支持设定词高亮与悬浮卡。
  - 落地可折叠右侧栏与最右竖向三页签：**通用**（2×2 最小集码字数据 + 常用功能方阵）、**出场**（更名为「本章出场设定」）、**外观**（内嵌排版与白天主题偏好实时调节）。
- **Phase 3 体验打磨**（2026-12-20）：
  - 左上角返回大厅按钮升级为图标 +「首页」等高横向胶囊按钮，与多书籍标签齐平。
  - 目录树（`CatalogSidebar.vue`）严格固定行高（`32px`），移入仅柔和加深背景、彻底消除行高跳动与行内按钮干扰；新增基于 Pointer Events 的长按/拖动排序与跨卷移动（拖动卷内章节时顶部 40px 标题栏原地切换为移出分卷放置区实现 0px 位移、带插入指示线与上下边缘自动滚动，松手后右下角 Toast 支持一键撤销）；右键菜单精简为「重命名 / 卷内新建章 / 删除」。
  - 新增目录一键整理菜单：支持「按标题序号一键归位」（楔子/序章归首、番外/后记归尾、中间无序号插曲原地钉住、有序号项按序归位，支持撤销）与「按当前顺序一键重编号」（按当前生效编号规则重刷旧序号前缀并保留副标题、跳过无编号特殊章，执行前提供逐项前后对比预览确认）。
  - 新增新建分卷与章节自动按序编号系统（`src/utils/numbering.ts`）：支持「中文序号 / 中文+数字序号 / 纯数字 / 英文 / 不自动编号」5 组格式及「全书连续递增 / 按分卷重新计数」双模式，采用「全局默认（我的）+ 单书独立覆盖（`book.json` `extensions.numbering` 同步）」架构，内置智能防重名算法（删章不撞号、带楔子不跳号），新建时自动预填前缀并将光标置于末尾；Rust `update_book` 命令同步支持可选 `extensions` 合并持久化。
- **废弃清理与边界收口**：
  - 按既定产品决策收口前端全局笔记入口，仅保留单书笔记。
  - 移除已被新架构完全替代的 6 个 Phase 1 旧壳文件：`BookSwitcherModal.vue`、`TypographyPopover.vue`、`SearchReplaceModal.vue`、`EntitiesView.vue`、`OutlinesView.vue`、`NotesView.vue`。

### 验证结果
- 前端 `npm run build`（`vue-tsc --noEmit && vite build`）零错误通过。
- 后端 `cargo test --lib` 全部 **9/9 单元测试通过**（新增 `phase3_profile_cover_reorder_stats_and_workspace_search` 集成测试），`cargo check` 零警告通过。

---

## 2026-12-20 — Phase 2 完成：全自动增量 WebDAV 同步引擎与左右 Diff 冲突合并

### 新增实现
- **安全凭证存储与 WebDAV 客户端**（`src-tauri/src/sync/{credentials,config,webdav}.rs`）：
  - 引入 `reqwest`（纯 Rust `rustls-tls`）、`sha2`、`hex` 与桌面端系统凭证库 `keyring`（Windows Credential Manager / macOS Keychain / Linux Secret Service）；密码永不写入工作区 JSON 或上传云端。
  - 实现 `WebDavProvider`（`SyncProvider` trait），支持 URL 逐段编码、会话级 `MKCOL` 目录缓存防限流、单次 `GET sync-manifest.json` 差异拉取与 `429`/`503` `Retry-After` 指数退避重试，兼容坚果云免费版与 Nextcloud/NAS。
- **三路增量同步引擎与冲突管理**（`src-tauri/src/sync/{engine,conflict,mod}.rs`）：
  - 实现基于 Local / Base / Remote 三路比对的增量同步，自动排除 `.paperkite/`、`trash/`、`*.tmp` 与 `*.conflict.*`。
  - 实现 `book.json` 分卷与章节字段级合并、`workspace.json` 书单合并及 `daily-stats.json` 合并，避免双端同时新建章节或书籍时互相覆盖。
  - 双端离线修改同一正文或文档时永不静默覆盖：保留较新版本为主文件、覆写前留 `pre-sync` 快照、另一端落盘 `.conflict.<tag>.<ts>.<ext>` 并在目录树标记 `hasConflict`。
  - 新增 7 个异步/安全同步 IPC 命令（累计 45 个 IPC 命令）：`get_sync_config`、`save_sync_config`、`test_sync_connection`、`trigger_sync`、`get_sync_status`、`list_conflicts`、`resolve_conflict`。
- **前端同步调度与左右 Diff 冲突合并视图**：
  - 新增 `src/stores/sync.ts`（支持「自动同步 / 仅手动同步」双模式与「打字停笔时自动同步」子开关、默认 15s 防抖 / 60s 最小间隔防限流、脏标记驱动的切章/切书同步、主动同步 3s 防连点、Windows 关闭软件前带 5s 超时兜底同步 / Android 切后台兜底同步，并调宽本地自动原子存盘防抖至 2s）。
  - 新增 `SyncSettingsModal.vue`（坚果云/Nextcloud 一键预设、坚果云应用密码配置指南、连接测试与立即同步）与 `ConflictMergeModal.vue`（左右分栏 Diff 对比、按段采用左/右/两侧保留、手工精修与解决前自动快照兜底）。
  - 升级 `App.vue` 顶栏动态同步状态灯与 `CatalogSidebar.vue` 章节冲突红色警告徽标。
- **同期缺陷修复**：
  - 修复 `OutlineScope` 与 `ExportScope` 缺少 `#[serde(rename_all_fields = "camelCase")]` 导致前端读取章节细纲与单章/分卷导出报错的问题，并补充回归单测。
  - 修复空白章节下编辑区 `.cm-content` 缺少满宽高导致点击下方留白不易聚焦的问题，并在 `App.vue` 补充可关闭错误横幅。

### 验证结果
- 前端 `npm run build`（`vue-tsc --noEmit && vite build`）零错误通过。
- 后端 `cargo test --lib` 全部 **8/8 单元测试通过**（含双端离线同步、目录字段级合并、正文冲突生成与解决、密码不落盘验证及枚举驼峰反序列化回归测试），`cargo check` 零警告通过。

---

## 2026-12-20 — 桌面端目标界面样式定型与路线图调整

### 决策变更
- **实施路线图重排**：将原 Phase 3（Android 适配）顺延至 Phase 4，在 Phase 2（WebDAV 同步）完成后插入 **Phase 3（桌面端新界面样式重构）**，避免在旧版布局上完成移动端适配后再返工；Phase 4 启动前再单独设计 Android 端样式。
- **双视图桌面工作台样式定型**（详见 `docs/design.md` 第 7 节）：
  - 全局外框采用顶部「首页按钮 + 多书籍标签页（无 `+` 号）」与右上角精简常驻栏「全局搜索 / 昼夜切换（记忆上次白天主题：纯白或护眼 ⇄ 暗黑）/ 用户头像（设置）/ Windows 窗口控制」，底部极简状态栏仅留左「同步状态与时间」、右「字数 + 存盘状态」。
  - 主界面（大厅）左侧固定四项导航「用户头像和用户名、书籍、码字数据、我的」；书籍页去分组与搜索框，支持可选封面图与排序；码字数据按最小实用集实现。
  - 书籍创作工作区采用最左侧竖向功能条（章节/设定/大纲/笔记/查找）+ 次左侧列表/查找栏 + 中间统一多标签栏（章节、设定、大纲、笔记同等开 Tab）+ 纯净正文区（无顶部工具栏，标题下方内嵌与单章细纲双向关联的可折叠「本章剧情」卡片）+ 右侧三页签辅助栏（通用：最小集码字数据+常用功能 / 出场：本章出场设定 / 外观：排版调节）。
- **产品边界与术语收敛**：
  - 取消全局笔记概念，设定、大纲、笔记全部收敛为单书维度（计划于 Phase 3 重构时收口前端入口）。
  - UI 界面中将技术术语「实体」更名为作家直观易懂的「出场 / 本章出场设定」。

---

## 2026-12-20 — Phase 1 完成：Windows 端完整本地写作闭环与一体化自定义标题栏

### 新增实现
- **Windows 一体化无边框标题栏**：隐藏原生系统标题栏（`decorations: false`），新增 `WindowControls.vue` 融入顶部导航栏最右侧，支持窗口拖拽与双击最大化，Android 端自动隐藏。
- **本地工作区与书卷章核心**：落地 `WorkspaceStore`（安全 ID 校验、首次自动初始化工作区）、多书切换与管理、分卷与无卷直属章节增删改排、原子存盘、自动防抖保存及每日字数流水（`daily-stats.json`）。
- **防丢稿双保险**：落地章节自动增量快照（满 5 分钟或净变 ≥ 300 字自动留档、50 份轮转、恢复/批量替换前兜底快照）与行级 Diff 对比恢复弹窗（`SnapshotModal.vue`），以及全链路软删除回收站（`TrashModal.vue`）。
- **分类设定集与自动词库高亮悬浮卡**：实现零依赖 Aho-Corasick 最长词优先匹配器（`src/editor/entityMatcher.ts`）与 CodeMirror 6 视口局部装饰层（含中文 IME 组合态保护与纯净模式一键切换），桌面端支持悬停悬浮卡（`EntityPopover.vue`），移动端支持底部轻巧胶囊与滑出设定抽屉；设定台（`EntitiesView.vue`）内置基于 Rust `aho-corasick` 的全书出场章节反查。
- **三级大纲与独立笔记**：实现全书总纲 / 卷纲 / 写作右侧栏实时对照细纲（`OutlinesView.vue`）及本书/全局独立笔记空间（`NotesView.vue`，支持置顶与标签检索）。
- **全局检索与导入导出**：实现跨全书查找替换（`SearchReplaceModal.vue`，`Ctrl+Shift+F`）、单章按缩进/空行格式化一键复制、TXT/Markdown 导出及按正则自动分章预览导入（`TransferModal.vue`），共计完成 38 个 Tauri IPC 命令。

### 验证结果
- 前端 `npm run build`（`vue-tsc --noEmit && vite build`）零错误通过；词库最长匹配与行级 Diff 运行时校验通过。
- 后端 `cargo test` 编译全部 38 个 IPC 命令并通过全部 4 个单元测试（含 `phase1_full_local_writing_workflow` 端到端集成测试）。

---

## 2026-12-20 — Phase 0 完成：工程骨架、双主题工作台与 Rust 首批模型落地

### 新增实现
- **工程脚手架**：初始化 Tauri v2 + Vue 3 (TypeScript) + Pinia + CodeMirror 6 + Rust 双端结构（`paperkite_lib` 支持 Windows 与 Android 入口），由 `src-tauri/icons/app-icon.svg` 自动生成全平台图标。
- **极简现代纯净风界面**：落地纯白 / 深灰暗黑双主题 Design Tokens（`src/styles/tokens.css`）、实时排版偏好弹窗（字体/字号/行距/段距/版心/视觉首行缩进）、三栏可折叠工作台、专注模式及移动端抽屉与中文标点快捷栏（`src/App.vue`）。
- **独立编辑器引擎**：完成纯 TypeScript 的 CodeMirror 6 封装（`src/editor/`）与 `EditorExtensionRegistry` 插件扩展口。
- **Rust 本地核心骨架**：落地 6 组 `schemaVersion: 1` 数据模型（均含 `extensions` 透传）、`PaperkiteError` 结构化错误、`atomic_write_bytes` 原子存盘原语、`SyncProvider`/`Exporter`/`Importer` Trait 契约及 `get_app_info` IPC 探针。

### 验证结果
- 前端 `npm run build`（`vue-tsc --noEmit && vite build`）零报错通过。
- 后端 `cargo test` 完整编译 Tauri v2 并通过全部单元测试（模型序列化往返与原子写入覆写测试）。

---

## 2026-12-20 — 项目启动：需求定型与架构文档体系建立

### 新增文档
- 建立根目录协作规则 `AGENTS.md` 与项目说明 `README.md`。
- 落盘完整设计总纲 `docs/design.md`、进度跟踪 `docs/progress.md`、接口与 Schema 台账 `docs/interfaces.md` 及本变更记录 `docs/changelog.md`。

### 关键架构决策（ADR 摘要）
1. **技术底座选定 `Tauri v2 + Vue 3 (TS) + CodeMirror 6 + Rust`**：
   - 原因：兼顾 Windows 与 Android 双端统一底层引擎（原子存盘、安全凭证、无跨域 WebDAV 同步），并依托 CodeMirror 6 稳定支撑长篇中文输入法、视口局部词库高亮与悬浮卡精准定位。
2. **正文采用极致纯文本 + 动态装饰层高亮**：
   - 原因：避免 Markdown 语法误解析小说常用符号，保证字数统计、Diff 合并与纯文本导出零污染；词库识别由 Aho-Corasick 自动机实时渲染，且保留 `format` 字段便于未来按需扩展轻量 Markdown。
3. **同步方案选定内置全自动增量 WebDAV（清单比对防限流）**：
   - 原因：无需用户自建服务器、免费适配坚果云等主流服务，且满足 BYOS 开源预留要求；通过云端 `sync-manifest.json` 单次请求比对差异规避频繁目录遍历导致的 `429` 限流。
4. **冲突与防丢稿策略选定「永不覆盖 + 冲突副本 Diff 合并 + 原子存盘 + 自动快照 + 回收站」**：
   - 原因：最大限度保障长篇创作数据安全，同时不因冲突弹窗粗暴打断写作心流。
5. **跨对话协作机制**：
   - 确立由 `AGENTS.md` 自动引导新对话同步上下文，所有文档回写与瘦身归档均遵循“先列摘要、确认后再写”与“删除现行废弃项必记入 `changelog`”原则。

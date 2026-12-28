# 变更与决策记录 (Changelog)

> 按时间倒序记录现行版本的重要功能实现、架构调整、接口演进与废弃原因。  
> **历史归档**：[项目启动至 v1.0.1（2026-12-20 ~ 2026-12-21）](archive/changelog-v1.0.md)

---

## 2026-12-28 — v1.4.0：云端拉取预览确认、安全防线、大书性能双端体验与工程收官（包 B/C/D 全闭环）

### 低危工程细节、架构债与测试盲区全量闭环（包 D，8 项）
- **`P2-04` 前端边界校验、日期兜底、行为型统一弹窗外壳与死代码清理**（`src/utils/{dialogStack,dateFormat,numbering}.ts`, `src/components/common/{AppModalShell,AppConfirmDialog,OperationLockOverlay,AppSelect,AppContextMenu}.vue`, 全站 16 独立 + 4 内联弹窗, `src/stores/ui/{useAppearanceSettings,useEditorPreferences,useSidebarViewState}.ts`, `src/stores/{sync,workspace}.ts`, `src/styles/modalA11yGuard.test.ts`）：
  - 新建 `dialogStack.ts` 与行为型统一外壳 `AppModalShell.vue`（全局模态栈顶层裁决 `Escape`/`Tab` 焦点环、执行期禁关、关闭焦点回弹、`OperationLockOverlay` 顶层阻塞），迁移全部 20 处模态弹窗并补充 `modalA11yGuard.test.ts` 防漏静态守卫；3 处移动端手势弹层补齐 `role="dialog"`/`aria-modal="true"`；`AppSelect` 与 `AppContextMenu` 补全 `↑/↓/Home/End/Enter` 键盘导航。
  - 为 `loadTypography`、`loadNumbering` 与同步间隔参数补齐 `Number.isFinite`/范围钳位与白名单校验；`dateFormat.ts` 新增 `formatTimeOnly`/`safeDateTimestamp` 消除全站 `Invalid Date`/`NaN` 排序风险；删除零引用 `src/styles/modal.css` 并在 `deleteBook` 同步回收 `bookSidebarStates[bookId]`。
- **`P2-05` 原子写盘加固、启动清扫与 `book_locks` 自动回收**（`src-tauri/src/{lib.rs,storage/mod.rs,transfer/staging.rs}`）：`atomic_write_bytes` 与 `copy_staged_to_destination` 统一复用 `rename_replace_with_retry`（Windows 杀软/索引器瞬时占用 5 次短重试，消除先删后重命名窗口）并在 Unix 追加父目录 `sync_all()`；启动后台线程按 1h TTL 清扫孤儿 `.*.tmp` 与 `exports-staging`（不误伤 Android SAF pending 源文件）；`book_locks` 改用 `Weak<Mutex<()>>` 保持互斥并自动回收死键。
- **`P2-06` 轻量冲突计数与手动墓碑清理**（`src-tauri/src/sync/{conflict,mod}.rs`, `src/types/models.ts`, `src/components/SyncSettingsModal.vue`）：新增 `conflict::count_conflicts` 供 `get_sync_status` 轻量计数；`prune_remote_blobs_impl` 顺带按宽限期走 `If-Match` CAS（遇 412 重试一次，全墓碑库至少留底 1 条防触发空清单护栏）清理过期 `deleted: true` 墓碑并经 `PruneRemoteBlobsReport.prunedTombstones` 在 UI 回报。
- **`P2-07` SemVer 2.0.0 与删章/恢复每日统计联动**（`src-tauri/src/{update.rs,storage/trash.rs,storage/catalog.rs}`）：`update.rs` 按 SemVer 2.0.0 §11.4 严格剥离 `+build` 并分段比对数字/字符预发布号；`move_chapter_to_trash`、`delete_volume(delete_chapters=true)` 与 `restore_trash_item(Chapter)` 同步刷新 `daily-stats.json` 的 `total_words` 与 `net_words` 差值。
- **`P2-08` 安装包、冷启动防闪白、Keystore `v2:` AAD 无损升级与 Capabilities 拆分**（`src-tauri/windows/installer.nsi`, `public/theme-init.js`, `index.html`, `src-tauri/plugins/paperkite-keystore/`, `src-tauri/tauri.conf.json`, `src-tauri/capabilities/{default,desktop}.json`）：NSIS 无条件检测 `$PreviousInstallDir` 并在既有安装时锁定 `/D=` 防止绕过覆盖确认页；外链 `public/theme-init.js` 在严格 CSP `script-src 'self'` 下消除深色模式闪白；`paperkite-keystore` 引入 `v2:` 封包（显式 `ivLen == 12`、`cipherBytes >= 16`、绑定 `accountStorageKey` 的 GCM AAD）且读取旧 `v1` 凭证自动无损重加密升级；`tauri.conf.json` 收敛 `targets: ["nsis"]` 并移除闲置 `wix` 配置，拆分跨端 `default.json` 与桌面 `desktop.json` 权限。
- **`P2-09` / `O-04` 与 `O-06` 构建收口及 4 个 Android 插件自动化单测**（`src-tauri/Cargo.toml`, `src-tauri/plugins/*`, `vite.config.ts`, `.github/scripts/android-release.mjs`, `.github/workflows/release.yml`, `.github/scripts/ci-scripts.test.ts`）：收口单一非虚拟 Cargo Workspace、删除 3 份插件冗余 `Cargo.lock` 并清零全部 9 条 `cargo clippy` 提示；配置 Vite 8 Rolldown `codeSplitting.groups` 拆出 4 个 vendor chunk 并将霞鹜文楷 CSS 改为选中楷体时按需动态加载；4 个 Android 插件全部抽离纯 JVM 可测 helper（`KeystoreCryptoEnvelope`/`TransferPathGuard`/`ImeThemeHelper`/`NavBackState`）并补齐 JUnit 4 + Rust workspace 单测（含 Windows MSVC 测试 manifest 注入），经 `android-release.mjs test-plugins` 接入 `release.yml` 打包前门禁。

### 云端同步拉取前预览确认与同步设置 UI 升级（里程碑 2）
- **两阶段拉取暂存与可读变更包导出后端**（`src-tauri/src/error.rs`, `src-tauri/src/sync/{config,engine,preview,mod}.rs`, `src-tauri/src/commands/{sync,transfer}.rs`, `src-tauri/src/lib.rs`）：
  - 新增 `PaperkiteError::SyncPlanStale`（`SYNC_PLAN_STALE`）、`SyncConfig.confirm_before_pull`（默认 `true`）与 `WorkspaceStore::disable_auto_sync`；`engine.rs` 抽离复用路径支持注入已预拉校验的字节与 `ExpectedRemoteManifestGuard`（ETag / `rev` / 全量条目哈希复核）。
  - 新增 `sync/preview.rs` 与 5 个异步 IPC 命令（`prepare_sync_plan`、`get_pending_sync_item_detail`、`commit_sync_plan`、`export_pending_sync_zip`、`cancel_sync_plan`，IPC 总数增至 95）：纯本地上传静默完成，远端变更先暂存于 `SyncManager` 内存（超过 `48 MiB` 或 `500` 文件自动退化轻量清单模式，按需单文件加载），解析可读作品/章节/大纲/设定/笔记名与精确 `+N/-M` 行数统计；另存 `.zip` 复用双端原生流式保存通道输出可读中文目录与 `变更摘要.txt`（零改本地与云端），保存成功或取消时联动关闭 `auto_sync` 切回仅手动同步。
- **前端预览确认弹窗、嵌套返回栈、状态入口与同步设置升级**（`src/types/models.ts`, `src/api/tauri.ts`, `src/stores/sync.ts`, `src/components/SyncPreviewModal.vue`, `src/components/SyncSettingsModal.vue`, `src/styles/base.css`, `src/App.vue`, `DesktopStatusBar.vue`, `SettingsMePanel.vue`, `LobbyView.vue`, `Mobile{BookHubView,BookWorkspace,ChapterEditorView}.vue`）：
  - 新增 `SyncPreviewModal.vue`（紧凑变更列表 ↔ 详情 Diff 子视图，支持「仅看变动行 / 查看全文」与 `DiffDegradedBanner`、`detailSeq` 防串态、`OperationLockOverlay` 应用锁定），接入 `App.vue` 全局返回栈与 `Escape`（详情态先退回列表，列表态触发取消二次确认，执行期禁关）。
  - `useSyncStore` 按触发来源路由：手动/启动拉取自动弹窗，写作中途后台同步仅挂起 `pending_pull` 状态点不打断输入，离开兜底跳过拉取；双端 6 处同步状态入口同步高亮 `pending_pull` 点击直达预览。
  - 统一 `.pk-switch` / `.pk-switch-thumb` 椭圆滑动开关样式至 `base.css`，`SyncSettingsModal.vue` 启用开关与拉取预览开关全部升级为左关右开椭圆滑块，并重写「重置同步基线」分点说明与确认文案。

### 大书性能与双端体验全量闭环（包 C，9 项）
- **`P0-14` 流式导入导出与 Android SAF 后台线程重构**（`PaperkiteAndroidTransferPlugin.kt`, `paperkite-android-transfer/src/{models,mobile,lib}.rs`, `transfer/{bundle,staging,mod}.rs`, `commands/transfer.rs`, `TransferDialog.vue`, `TransferImportPanel.vue`）：
  - Android SAF 导出改为 `SharedPreferences` 持久化 `pendingSourcePath` + 单线程后台线程池 64 KiB 流式拷贝防 ANR，并新增 `pickImportFileToStaging` 后台流式选文件暂存命令。
  - Rust 书包导出改为直接流式写入临时文件 `ZipWriter::new(BufWriter<File>)` + 原子重命名，桌面暂存搬运改流式 `io::copy`；新增 `pick_import_file`、`preview_import_book_bundle_path`、`execute_import_book_bundle_path`、`discard_staged_import_file` IPC（IPC 总数增至 90），Tauri 端导入 `.zip` 书包直读原生路径彻底告别 Base64 内存峰值。
- **`P1-07` 后端异步化、流式哈希缓存与写放大治理**（`commands/{catalog,content,search,snapshot}.rs`, `util.rs`, `sync/{path_filter,engine,mod}.rs`, `storage/{catalog,workspace}.rs`, `search/mod.rs`）：
  - 4 个核心命令模块全部迁至 `async + spawn_blocking` 避免阻塞主线程；`walk_sync_files_with_cache` 改用 64 KiB 流式 `sha256_file_hex` 并引入进程级保守 `(size, mtime > 2s)` 哈希缓存；抽取 `read_chapter_with_meta` 消除检索/导出循环重复解析 `book.json`，`replace_in_book` 改为单次写盘批量更新元数据，`sync_book_summary_words_unlocked` 在字数不变且 60 秒内跳过冗余 `workspace.json` 重写。
- **`P1-08` 前端大书热路径与长列表懒渲染**（`useCatalogActions.ts`, `createEditor.ts`, `privacyMode.ts`, `diff.ts`, `sidebarList.css`, `CatalogSidebar.vue`）：
  - `chaptersInVolume` 升级为 `chaptersByVolumeMap` computed Map O(1) 查表；长文本（`> 16k` 字符）编辑 `onChange` 走 80ms 节流合并（附 `flushPendingChange`）；`privacyMode` 空视口直接返回 `Decoration.none`；`diff.ts` Myers 预算精确计入内层 `k` 与 snake 步数防冻结；目录/设定/笔记长列表启用 `content-visibility: auto` 无侵入懒渲染并保留拖拽排序。
- **`P1-11`/`P1-12`/`P1-14`/`P1-15` 双端手势、IME 与 Android 原生深度适配**（`usePointerDragStateMachine.ts`, `pointerGesture.ts`, `useMobileEdgeSwipe.ts`, `createEditor.ts`, `AppContextMenu.vue`, `useAndroidImeState.ts`, `PaperkiteAndroidNavPlugin.kt`, `useAppBackNavigation.ts`, `PaperkiteAndroidImePlugin.kt`, `tokens.css`, `base.css`）：
  - 拖拽状态机补 `blur`/`visibilitychange` 取消、`Escape` 阻断与异常清理；主指针过滤与 `180ms` click 抑制窗；边缘手势补 `touchcancel`/多指重置/非折叠选区与横向滚区避让；`insertText` 避让 `view.composing` 与选区 clamp；右键菜单捕获阶段阻断 `Escape` 穿透；视口宽度变化 `> 40px` 重置 `baselineHeight`。
  - Android 返回插件改默认 `OnBackPressedCallback(false)` 并通过 `window.__paperkiteAndroidNav.setBackInterceptEnabled` 按活跃层动态同步（释放 Android 13–15 Predictive Back），原生桥存在时停用 `history.pushState` 哨兵；Android IME 插件经 `WindowInsetsControllerCompat` 同步三主题状态栏/导航栏明暗图标、API 30–34 透明系统栏与短边挖孔，并下发 `--pk-safe-left`/`--pk-safe-right` 避让横屏挖孔。
- **`P2-02`/`P2-03` 浮层、返回栈与体验修补**（`EntityPopover.vue`, `ChipListEditor.vue`, `MobilePunctuationBar.vue`, `useMobileNavigation.ts`, `App.vue`, `EntityEditForm.vue`, `createEditor.ts`, `imageCompress.ts`, `transfer/chapters.rs`, `TransferDialog.vue`, `transferHelpers.ts`）：
  - 设定悬浮卡改挂载后实测宽高防溢出；标签浮层提升 `z-index: 280` 与 `Escape` 阻断；移动端自定义标点弹窗纳入全局返回栈；设定详情文本框改为 RAF 合并自适应测量减少强制回流；`formatContent` 按段落与非空白偏移保光标；透明 PNG/WebP 压缩保留透明通道不黑底；新增 `import_txt_as_new_book` 实现 TXT 建书失败原子回滚不留空书；浏览器导出改为延迟 `1000ms` 释放 Blob URL。

### 安全防线全量闭环（包 B，7 项）
- **`P0-11` 精确 CSP、Markdown 严格白名单与外链统一拦截**（`src-tauri/tauri.conf.json`, `src/utils/markdown.ts`, `src/utils/markdown.test.ts`, `EntityArchivePreview.vue`, `MobileEntityPreviewSheet.vue`, `SettingsAboutPage.vue`）：
  - 启用生产 `csp` 与开发 `devCsp`（放行本地资源、CodeMirror/Vue 内联样式、`data:`/`blob:` 本地图片及 Tauri `ipc:` 通道，禁对象/表单/外嵌）。
  - `renderSafeMarkdown` 切换为显式最小安全标签与属性白名单（禁用 `<img>`、表单、脚本、`style`、`iframe`、`svg` 及 `data-*`/`aria-*`），仅允许无 userinfo 的 `https://` 链接并强制 `rel="noopener noreferrer"`；三处 `v-html` 视图统一接入 `handleSafeMarkdownLinkClick` 经后端 `open_external_url` 调起系统浏览器。
- **`P0-12` 应用内更新安全与强制 `SHA256SUMS.txt` 校验**（`src-tauri/src/update.rs`, `.github/scripts/publish-release.mjs`, `.github/scripts/ci-scripts.test.ts`）：
  - 发版脚本自动生成并上传 GNU coreutils 格式 `SHA256SUMS.txt`（拒绝外部预置清单）。
  - 客户端锁定本仓发布路径、配置自定义逐跳 HTTPS 官方域重定向策略、限制 API（`2 MiB`）/清单（`64 KiB`）/安装包（`256 MiB`）体积上限、引入全局原子并发锁与 `<appDataDir>/updates/upd_<ulid>` 私有隔离目录（自动清扫超 24h 旧目录），并在 Windows 自动安装前强制计算比对 SHA-256（缺清单或失配一律拒绝安装并引导手动下载）。
- **`P1-03` 残余与 `P1-04` 路径白名单、资源硬上限与导入失败原子回滚**（`storage/{mod,snapshot}.rs`, `sync/webdav.rs`, `transfer/{chapters,bundle}.rs`, `commands/transfer.rs`）：
  - 封面导出改走 `allowed_image_mime_for_rel_path`（精确匹配 `avatar.*`/`cover.*`）+ `safe_resolve_rel_path` + `2 MiB` 上限；补齐本地图片（`2 MiB`）、快照解压（`32 MiB` 防 gzip 炸弹）、WebDAV 清单/文件（`16`/`64 MiB`）、ZIP Base64/单 JSON（`180`/`32 MiB`）与 TXT 分章（`50 MiB` / `5,000` 章 / 正则 `2 MiB` 限额 / 禁零宽匹配）上限。
  - `bundle.rs` 预览与导入共享 `validate_and_parse_bundle`（不再 `.ok()` 静默吞错），并在内存预检通过后再落盘；TXT 与书包导入中途失败自动硬回滚新建章节或整书（遵守 `book -> workspace -> snapshot` 锁序，不进回收站）。
- **`P1-06` 日志滑动去重窗、硬上限与全量脱敏**（`src-tauri/src/logging.rs`）：升级 32 键滑动去重窗防 A/B 交替绕过；轮转失败降级截断或跳过写入死守 `4 MiB` 硬上限；补齐 ANSI/控制字符、`Authorization`、URL userinfo、密钥键值与 OS 用户名路径脱敏，panic hook 改为 `try_lock` 防自死锁。
- **`P1-16` Android SAF 导出受控目录校验与异常清理**（`PaperkiteAndroidTransferPlugin.kt`）：双阶段校验 `canonicalFile` 位于受控 `exports-staging` 目录，清洗建议文件名，并在写入流异常分支调用 `DocumentsContract.deleteDocument` 清理半成品 SAF 文档。
- **`P1-17` 发版流水线物理隔离与锁版本**（`.github/workflows/release.yml`, `.github/scripts/android-release.mjs`, `.github/scripts/ci-scripts.test.ts`）：Android 构建拆分为零 Secrets 的 `build-unsigned` 与仅注入签名 Secrets 的 `sign`（脚本子进程剥离多余敏感 env，绝不透传 `ANDROID_KEYSTORE_BASE64`）；8 处 GitHub Actions 全量锁定官方 40 位 commit SHA，锁定 Rust `1.100.1`、NDK `30.`、Build-Tools `37.`，并补充 Windows `cargo clippy`。

### 新增与优化
- **新增「清空云端全部同步数据」与同步维护分区**（`src-tauri/src/sync/{config,webdav,mod}.rs`, `src-tauri/src/commands/sync.rs`, `src-tauri/src/lib.rs`, `src/types/models.ts`, `src/api/tauri.ts`, `src/stores/sync.ts`, `src/components/SyncSettingsModal.vue`, `src/stores/sync.test.ts`）：
  - 新增 `SyncProvider::delete_remote_root`、`SyncManager::clear_remote_sync_data` 与 `clear_remote_sync_data` 异步 IPC 命令（IPC 总数增至 85）：对非空专属同步目录发整目录 `DELETE`（`2xx`/`404` 幂等成功，失败绝不误清本地状态），成功后自动重置本机同步基线并关闭 `enabled` 同步开关，完整保留本地作品与稿件。
  - 同步设置弹窗拆分出独立「同步维护与数据清理」分区，以直白文案区分并承接「清理历史对象」「重置同步基线」「清空云端全部同步数据」三项维护能力（高危确认框明示完整云端路径并接入弹窗执行期 `isBusy` 禁关）。
- **收拢五处编辑器保存注册表样板**（`src/stores/workspace.ts`, `src/stores/workspace/useChapterDraft.ts`, `src/components/workspace/{EntityTabEditor,NoteTabEditor,OutlineTabEditor}.vue`, `src/stores/workspace.test.ts`）：
  - 在 `workspace.ts` 抽离统一辅助函数 `registerAutoSaveController`，封装 `isDirty`/`onSuspend`/`onAbandon`（先执行业务回调再 `reset("saved")`）/`waitForInFlight`/`onResume`（支持 `canResume` 守卫），替换全仓 5 处手写注册样板并补齐单测。

### 变更与废弃原因
- **废弃 `remoteBasePath` 为空（直写 WebDAV 根目录）的支持**（`src-tauri/src/sync/{config,webdav}.rs`, `src/stores/sync.ts`, `src/components/SyncSettingsModal.vue`）：原因——防止整目录清理误删用户网盘根目录，且当前无空目录存量用户；前后端统一校验云端同步目录必填且禁止 `.`/`..` 及空段。
- **移除更新日志与外链打开的 `http://` 放行与 `window.open` 兜底**（`src/utils/markdown.ts`, `SettingsAboutPage.vue`）：原因——统一收口至仅 `https://` 并经后端 `open_external_url` 调起系统浏览器，失败回退剪贴板复制，彻底杜绝 WebView 内部跳出或明文降级链接。
- **移除 Windows 自动更新无校验直装与共享 `%TEMP%\PaperkiteUpdate` 暂存路径**（`src-tauri/src/update.rs`）：原因——消除未验证二进制执行与共享临时目录劫持风险；历史未附 `SHA256SUMS.txt` 的旧版本不再走应用内一键安装，统一引导前往 GitHub 发布页手动下载。

---

## 2026-12-28 — v1.3.5：交互锁定做减法、WebDAV 同步护栏与云端历史对象手动清理

### 交互减法与前端防复活收口
- **统一轻量全屏操作锁定遮罩与弹窗执行期禁关**（`src/stores/operationLock.ts`, `src/components/common/OperationLockOverlay.vue`, `src/App.vue`, `useBatchFormatting.ts`, `BookSearchSidebar.vue`, `CatalogSidebar.vue`, `OutlineListSidebar.vue`, `useTaggedListSidebar.ts`, `SnapshotModal.vue`, `TrashModal.vue`, `TransferDialog.vue`, `SyncSettingsModal.vue`, `ConflictMergeModal.vue`, `src/stores/sync.ts`）：
  - 新增 `useOperationLockStore` 与 `OperationLockOverlay`（短操作延迟 180ms 显字防闪烁，同时通过 capture 阶段键盘拦截与全屏遮罩锁死输入、快捷键、切页与 Android 返回键），复用于全书批量排版（章节/大纲/笔记）、书内批量替换与批量删除/批量清空。
  - Windows 关窗退出采用锁定遮罩方案 A：本地刷盘成功后若需退出同步，立即弹出不可编辑的同步进度遮罩并附「跳过同步直接退出」按钮；**移除**原退出同步后的二次刷盘逻辑与 `useBatchFormatting` 内冗余的边改盘边输入并发守卫状态机。
  - `SnapshotModal`、`TrashModal`、`TransferDialog`、`SyncSettingsModal` 补齐执行期禁关（拦截遮罩、`×`/取消按钮、`Escape` 与 Android 返回键）；`ConflictMergeModal` 打开期间暂停后台自动同步排程（`pauseAutoSync`/`resumeAutoSync`），若已有同步在途则禁用合并/丢弃并提示等待。
- **前端防复活根因收拢、移动端修补与 CSS 静态守卫**（`useAutoSaveController.ts`, `useChapterDraft.ts`, `workspace.ts`, `useWorkspaceTabs.ts`, `useCatalogActions.ts`, `OutlineTabEditor.vue`, `{Entity,Note}TabEditor.vue`, `MobileLeftDrawer.vue`, `MobileBookWorkspace.vue`, `ConflictMergeModal.vue`, `scopedCssGuard.test.ts`）：
  - `useAutoSaveController` 内置 `isSuspended` 挂起态并由 `useChapterDraft` 接入统一全局 Flush 注册表（覆盖全部五类编辑器）；`closeTab(..., { skipFlush: true })` 先清空已删章节状态再切邻近页签，`deleteVolume`/`deleteChapter`/`batchDeleteChapters` 补齐 `excludeDocKeys`、`awaitInFlightPendingSaves`、失败 `resumePendingSaves` 与批量删除后统一关标签。
  - 大纲广播刷新移除 `force: true` 保护内嵌脏章纲；`EntityTabEditor`/`NoteTabEditor` 仅卸载或切文档时抑制 `saved` 事件，修复移动端 `"new"` 卡死；移动端左抽屉与退页补齐防重入锁。
  - 修复 `ConflictMergeModal.vue` 4 处未定义变量 `--danger` → `--status-danger`，并在 `scopedCssGuard.test.ts` 固化全站未定义 CSS 自定义属性静态检查。

### 后端 WebDAV 同步做减法、显性护栏、云端历史清理与本地回收站加固
- **移除同步末尾即时自动 `DELETE` 并新增云端历史对象手动清理**（`sync/{engine,mod,webdav}.rs`, `commands/sync.rs`, `lib.rs`, `SyncSettingsModal.vue`）：
  - 保留 `blobs/<sha256>` 不可变上传防并发撞车，**永久移除**同步末尾对 `blobs/*` 的即时自动 `DELETE` 与 `obsolete_remote_keys`/`uploaded_blobs_all_attempts` 追踪逻辑，从根源消除跨端 GC 误删活跃对象风险。
  - 新增 `SyncProvider::list_blobs`（WebDAV `PROPFIND` `Depth: 1` 纯 Rust XML 解析与路径白名单校验）、`SyncManager::prune_remote_blobs` 与 `prune_remote_blobs` IPC 命令（IPC 总数增至 84），在同步设置页提供「清理历史对象」低频手动入口，仅在远端清单有效且超过安全宽限期（默认 24 小时）后清理未被引用且时间戳可确认的冗余 `blobs/*` 对象。
- **同步显性护栏与本地回收站加固**（`sync/{engine,config,conflict}.rs`, `commands/sync.rs`, `storage/trash.rs`）：
  - 空远端清单拦截补齐 `remote_manifest.files.is_empty()`；同源密码迁移新增 `username` 一致性校验；412 重试循环外累加落盘计数；冲突文件名升级毫秒精度（兼容旧秒级格式解析）；`save_sync_config`/`resolve_conflict`/`discard_conflict`/`reset_sync_baseline` 全部改为 `async + spawn_blocking` 避免阻塞 UI/安卓主线程。
  - 回收站损坏或缺失 `meta.json` 时保护全部含载荷目录（章/大纲/设定/笔记/书），单删/清空/过期清理均按 `book -> workspace -> snapshot` 单向无环锁序补齐 `book_lock`。

---

## 2026-12-28 — v1.3.4：防丢稿闭环、并发与事务容灾、WebDAV 同步一致性及安全边界加固

### 写作防丢稿与前端保存链路
- **统一自动保存控制器与全局 Flush 注册表**（`src/composables/useAutoSaveController.ts`, `useChapterDraft.ts`, `workspace.ts`, `useWorkspaceTabs.ts`, `NoteTabEditor.vue`, `OutlineTabEditor.vue`, `EntityTabEditor.vue`）：收口 single-flight 合并写盘、编辑代次与 `resetVersion` 纪元隔离；三大辅助编辑器接入全局 `flushPendingSaves(): Promise<boolean>` 与卸载期在途保存跟踪，修复复用切换串写/失步及新建保存 `"new" -> id` 失焦竞态；标签关闭/切换改为成功后提交防悬空 key；Android 切后台无条件优先本地落盘，Windows 关窗确认防重入、自动更新/快照/冲突合并/导入导出与删除前统一校验刷盘结果并阻断静默丢稿。
- **跨文档 Undo 隔离、IME 保护与快照/冲突/批操作闭环**（`createEditor.ts`, `NovelEditor.vue`, `privacyMode.ts`, `entityHighlight.ts`, `modalLauncher.ts`, `SnapshotModal.vue`, `sync.ts`, `ConflictMergeModal.vue`, `useBatchFormatting.ts` 等）：`NovelEditor` 绑定 `docKey` 切换原地 `resetDocument` 隔离跨文档 Undo 历史，外部 `setContent` 默认不入撤销栈并 `try/finally` 保护；隐私模式与词库高亮移除组合期 DOM 破坏分支并妥善取消卸载 RAF；补齐目录入口与无参快照恢复 `onRestored` 闭环；同步 Store 升级单调版本计数与 `syncBeforeLeave` 等待在途同步且失败不二次触发退避惩罚；冲突合并按 ID 监听、增加手改防误覆写确认并定向刷新已打开的大纲/笔记/设定编辑器；补全跨入口刷盘、`seq` 竞态守卫、统一异常提示并清零全站未定义 CSS 变量。

### 后端并发事务、WebDAV 同步一致性与安全边界
- **路径安全、启动降级自救与全链路写锁/两阶段事务**（`util.rs`, `path_filter.rs`, `storage/{mod,catalog,trash,entity,outline,note,snapshot,workspace}.rs`, `search/mod.rs`, `lib.rs`, `commands/system.rs`）：`safe_resolve_rel_path` 与同步白名单封堵 Windows 盘符前缀、NTFS ADS 与非法 ID；启动初始化失败转入 `StartupHealth` 安全保护模式，新增 `get_startup_status` 与 `rebuild_workspace_index`（IPC 总数增至 81，先全量校验子书再备份旧索引，高版本 Schema 含 `u64` 截断防护一律拒覆写）；全写路径与 `replace_in_book`/`restore_snapshot` 补齐 `book_lock -> workspace_lock -> snapshot_lock` 无环锁及 `*_locked` 原语；回收站/删卷/换图改两阶段先写后删（回滚失败不删正本，恢复缺 `content.txt` 显式报错）；`read_chapter` 对缺 `.txt` 文件显式报错不再静默返回空串；`open_external_url` 改用 `Url::parse` 严检 HTTPS。
- **WebDAV 乐观并发锁、防 TOCTOU 与真三路合并**（`error.rs`, `sync/{mod,config,webdav,merge,engine,conflict}.rs`）：`SyncProvider::put_manifest` 升级为带 `If-Match`/`If-None-Match` 的乐观并发协议，遇 `412` 自动重试且将本地基线落盘与远端对象删除延后至 CAS 提交成功后执行；结构化索引 JSON 损坏显式报错中止不坠入文本冲突；落盘前锁内复核 SHA-256 防 TOCTOU 覆盖实时输入，上传与收敛哈希均取自实测字节；补齐 `workspace.json`、`book.json`（含 `bookOutlines` 及各字段）与 `daily-stats.json` 三方合并；`hasConflict` 改为本地目录 `.txt` 扫描实时派生（不再污染云端 `book.json`）；冲突解决按路径白名单校验 JSON/锁归属并拒绝纯文本覆盖图片二进制；`Retry-After` 与退避钳制 `<= 3600s` 并使用 `checked_add_signed`；公网 WebDAV 强制 HTTPS（局域网/回环放行 HTTP）并禁止跨协议/跨主机/跨端口重定向；更新退出前通过 `SyncManager::wait_until_idle` 等待在途同步收尾。
- **二审漏洞收口与全链路回归加固**（`engine.rs`, `merge.rs`, `conflict.rs`, `workspace.rs`, `trash.rs`, `util.rs`, `App.vue`, `useAutoSaveController.ts`, `EntityTabEditor.vue`, `NoteTabEditor.vue`, `OutlineTabEditor.vue`, `MobileLeftDrawer.vue`, `ConflictMergeModal.vue`, `useBatchFormatting.ts`, `useBookContentActions.ts`, `workspace.ts`, `PaperkiteKeystorePlugin.kt`）：
  - **后端容灾与同步闭环**：WebDAV 全路径下载强制校验实测 SHA-256 与清单一致（失配返 `SyncPreconditionFailed` 中止，杜绝并发覆盖后误走收敛吞稿），Case 1/3 拉取核心 JSON 补齐结构与 `schemaVersion` 校验；头像/封面二进制冲突改按 LWW 收敛且 `resolve_conflict` 强检 JSON ID 与路径一致并补齐 `profile.json` 解决分支；卷/章删改判定移除纯重排条件；索引重建改复制备份避免写失败丢 `workspace.json`；回收站删源校验回滚、设定/笔记防覆盖恢复并保护无 `meta.json` 的残留书籍目录；补齐多处 `UnsupportedSchemaVersion` 透传与 `safe_resolve_rel_path` Windows 保留名/尾点空格拦截。
  - **前端防丢稿闭环**：修复 Windows 关窗连点绕过 `preventDefault` 强杀及异常分支误销毁；补齐状态栏同步/设置同步/快捷复制/新建章节/增删作品与移动端左抽屉全量刷盘校验；`useAutoSaveController` `while (inFlightPromise)` 消除跨纪元并发双发；`EntityTabEditor` 迁移接入 `useAutoSaveController` 并统一空名称阻断语义；新增 Store 级 `suspendPendingSaves`/`abandonPendingSaves` 与 `closeTab(skipFlush)` 彻底消除侧栏删除脏设定/笔记/总纲后的“复活”缺陷；加固冲突合并手改快照锁定、辅助编辑器复用/切换隔离与 `useBatchFormatting` 代次防覆盖。
- **三审全量漏洞收口（2 P0 + 12 P1 + 10 P2）与内容寻址同步演进**（`models/sync.rs`, `sync/{config,webdav,engine,conflict,path_filter,mod}.rs`, `commands/sync.rs`, `lib.rs`, `storage/{outline,trash,entity,note,catalog}.rs`, `util.rs`, `PaperkiteKeystorePlugin.kt`, `useAutoSaveController.ts`, `workspace.ts`, `useChapterDraft.ts`, `useWorkspaceTabs.ts`, `useBookContentActions.ts`, `useCatalogActions.ts`, `useOutlineAndTagActions.ts`, `useBatchFormatting.ts`, `Mobile{BookWorkspace,ChapterEditorView}.vue`, `MobileLeftDrawer.vue`, `{Entity,Note,Outline}TabEditor.vue`, `OutlineListSidebar.vue`, `ConflictMergeModal.vue`, `SyncSettingsModal.vue`, `App.vue`, `BookSearchSidebar.vue`, `GlobalSearchModal.vue`, `EntityAppearancesView.vue`, `BookshelfPanel.vue`）：
  - **WebDAV 同步与冲突容灾**：`save_sync_config` 切换目标自动重置本地基线与 `sync-bases/`，限制自动密码迁移仅同源并延迟至写盘后删旧键；远端 `sync-manifest.json` 缺失且本地基线非空时中止同步防止清空本地书库，新增 `reset_sync_baseline` IPC 与设置页手动恢复入口；`SyncFileEntry` 新增可选 `remoteKey`，新上传写入不可变对象路径 `blobs/<sha256>`（读时回退旧 `rel_path` 兼容存量库），CAS 成功后仅安全回收未引用旧键，根治 412 并发覆写死锁与延迟 DELETE 竞态；补齐 `fetch_manifest` 高版本 `schemaVersion` 拦截、Case 0 持锁哈希复核、核心索引前置预检、`entities`/`notes` 及 Case 3D 全量 JSON/ID 校验、`remove_synced_file_if_unchanged` 失败保基线与 409/404 全目录缓存清空；`list_conflicts` 显式暴露 `targetMissing`/`readError`，`resolve_conflict` 校验父书存在，新增 `discard_conflict` IPC 与弹窗「丢弃冲突副本」操作（IPC 总数增至 83）。
  - **本地存储与 Android Keystore**：`delete_book_outline` 改为先提交 `book.json` 再删 `.md`；回收站 `purge_trash_dir_unlocked` 透传高版本 Schema 错误并保护损坏元数据下的书籍目录，`cleanup_artifacts_for_trash_item` 删快照/基线前校验线上资源未存活，`restore_trash_item` 先删 `meta.json` 再清目录；`save_entity_locked`/`save_note_locked` 校验所属书存在并拒绝不存在 `Some(id)` 防止删后复活或幽灵目录；`reorder_catalog` 校验 `volume_id` 存在；`safe_resolve_rel_path` 封堵尾随空格保留名与 `CONIN$`/`CONOUT$`；Android Keystore `getPassword` 读完后幂等补清残留旧版 `SharedPreferences`。
  - **前端状态机与双端闭环**：`useAutoSaveController` 修复 `canSave` 途中断开卡死 `"saving"` 并新增 `waitForInFlight`/`resume`；删设定/笔记/总纲先挂起并等待在途保存结束，失败自动恢复定时器，批量删除补齐 `try/finally`；`reloadAfterSync` 改在读盘前采集纯净态与版本号防覆写新稿；`useWorkspaceTabs` 补全 `tabActionSeq` 守卫、异步后重算最新标签列表与跳过已激活同章重读，`selectBook` 切书先清空残留 `currentChapterId`，`openBookInTab` 先加载成功再更新标签与界面；移动端左抽屉接入系统返回键异步刷盘校验，章节页切抽屉章纲先刷盘；`useBatchFormatting` 补齐 `OutlineTabEditor` 脏态检查、笔记 `updatedAt` 并发复核与非当前章切入跳过；`OutlineListSidebar` 单条清空复用 `batchClearOutlines`；补齐 Windows 退出同步后二次补刷、冲突合并 `resolving` 期间禁用 `Escape`/返回键强关，以及搜索/替换/出场统计/书架编辑的多处刷盘与竞态守卫。
- **Android Keystore 凭证容灾加固**（`PaperkiteKeystorePlugin.kt`）：引入统一 `vaultLock` 串行化密钥创建与 RMW 事务，`writeVault` 补齐 `fd.sync()` 并移除非原子回退；`readVault` 损坏先备份 `.corrupt.*.bak`（降级复制后校验原文件隔离防无限刷备份）并如实反馈备份状态；`getPassword` 仅对永久密钥/密文失效异常删除单条凭证，旧库清理改为同步 `commit()` 并校验结果。

---

## 2026-12-28 — v1.3.3：紧急修复安卓端唤起输入法闪白退回及 scoped CSS 误编译隐患

### 缺陷修复与回归护栏
- **根治安卓端进入编辑页点击正文闪白屏且输入法退回无法输入**（`src/styles/base.css`, `src/views/LobbyView.vue`, `src/views/mobile/MobileBookHubView.vue`, `src/composables/useAndroidImeState.ts`, `src/composables/useAndroidImeState.test.ts`）：修复 `v1.3.2` 在 `<style scoped>` 中使用 `:global(html[data-paperkite-ime-*]) .xxx` 被 `@vue/compiler-sfc` 整条替换为 `html[data-paperkite-ime-*] { display: none }` 导致软键盘弹出瞬间隐藏整个根文档并强制失焦的问题；将底栏 IME 隐藏规则收口至全局 `base.css`（`.pk-ime-hide-bar`），并补充 `isEditableElement` 对 Chromium `EditContext` 的识别。
- **修复设定图标暗色模式 `:global` 误编译并统一语义色标 Token**（`src/styles/tokens.css`, `EntityArchivePreview.vue`, `EntityEditForm.vue`, `EntityPopover.vue`, `MobileEntityPreviewSheet.vue`）：清除两处 `:global([data-theme="dark"]) .tone-*` 误编译为 `[data-theme=dark]{color:#fbbf24}` 的根节点颜色污染，抽离 `--entity-{location,faction,artifact}-fg` 三主题语义变量并在全站设定视图统一复用。
- **新增 Vue SFC `<style scoped>` 编译守卫单测**（`src/styles/scopedCssGuard.test.ts`, `vitest.config.ts`）：全仓扫描并编译所有 `.vue` 样式块，阻断 `<style scoped>` 内误用 `:global(...)` 与裸根节点隐藏/主题污染规则回流。

---

## 2026-12-25 — v1.3.2：纯视觉独立排版体系、移动端交互修复、Diff 算法与统一手势状态机升级

### 缺陷修复与移动端体验优化
- **根治移动端空白编辑页双光标分裂**（`src/editor/cleanPlaceholder.ts`, `createEditor.ts`, `novelLayout.ts`, `privacyMode.ts`）：移除 `@codemirror/view` 内置 `placeholder()`（其 `contenteditable="false"` 内联节点与 `cm-widgetBuffer` 会导致 Android WebView 原生水滴手柄吸附至占位文案末尾与自绘光标分裂），改用 `.cm-scroller` 内独立纯视觉覆盖层实现占位提示（仅 `doc.length === 0 && !view.composing` 时显示，用户输入任意字符含空格立即隐藏，且对齐纯视觉缩进）。
- **修复移动端下抽屉遮罩点击偶发不关闭与标点栏失灵/收起键盘**（`src/directives/backdropClose.ts`, `MobileBottomSheet.vue`, `MobilePunctuationBar.vue`, `createEditor.ts`）：`v-backdrop-close` 增加 `pointerId` 严格校验与触控 `pointerup`（位移 `<= 14px`）直关 + `350ms` 合成点击防重入，`.sheet-mask` 补充 `touch-action: manipulation`；标点栏接入统一手势状态机 `onTap` 路径（`window` 级跟踪、放宽位移/滚动容差至 `12px`/`8px`、按钮增加 `tabindex="-1"` 与 `@mousedown.prevent`、容器设 `touch-action: pan-x`），`insertText` 补充 `scrollIntoView: true`。
- **修复软键盘顶起底部导航栏并优化「新建」弹窗体验**（`useAndroidImeState.ts`, `App.vue`, `LobbyView.vue`, `MobileBookHubView.vue`, `CatalogSidebar.vue`, `CreateItemModal.vue`）：新增根级 `useGlobalImeDomSync()` 维护 `html[data-paperkite-ime-visible]`（不污染原生插件专属的 `data-paperkite-ime-open`），软键盘展开时隐藏大厅与书籍页底部导航栏；书籍页三点菜单移除「新建分卷」，目录右侧「新建章节」改为「新建」，在 `CreateItemModal` 顶部内嵌「章节 / 分卷」切换并补齐 `<Transition name="pk-modal" appear>` 入场及视口/高度变化的 FLIP 平滑补间动画。

### 新增功能与架构升级
- **章节 / 大纲 / 笔记独立纯视觉缩进与三档段落空行**（`useAppearanceSettings.ts`, `novelFormatting.ts`, `NovelEditor.vue`, `SettingsEditorPage.vue`, `AssistAppearanceSection.vue`, `RightAssistPanel.vue`, `MobileBottomSheet.vue`）：
  - 排版配置升级至 `typographyVersion = 3`（平滑迁移 v2 布尔配置至章节规则），章节、大纲（含章纲卡片）与笔记分别独立配置「首行缩进（纯视觉 CSS `text-indent: 2em`）」与「段落空行（`不空行` / `空一行` / `空多行`）」，三者默认均为「首行缩进开 + 空一行」；
  - 「空一行」模式下按回车（含移动端 `inputHandler`）无条件插入 `\n\n` 且不修改用户输入；一键排版在「空多行」下原样保留已有空行数，并统一清理旧稿段首全角空格；设置页采用三段 Tab 切换并联动预览，编辑页外观栏默认绑定当前文档类型并可随时切换。
- **目录级批量「一键排版」与系统快照兜底**（`src-tauri/src/storage/snapshot.rs`, `commands/snapshot.rs`, `lib.rs`, `src/api/tauri.ts`, `useBatchFormatting.ts`, `CatalogSidebar.vue`, `OutlineListSidebar.vue`, `NoteListSidebar.vue`, `MobileBookHubView.vue`）：新增 `create_system_snapshot` IPC 命令（总数增至 79，支持 `pre-batch-format` 等白名单原因并归入自动/系统 30 份配额，不侵占用户手动配额）；在章节、大纲、笔记双端对称右上角三点菜单接入确认式目录批量排版。
- **全仓滑条样式统一复用**（`src/components/common/AppRangeSlider.vue`, `SettingsEditorPage.vue`, `AssistAppearanceSection.vue`, `PrivacyModePanel.vue`）：抽离公共滑条组件对齐隐私模式视觉样式，全仓 11 处 `<input type="range">` 统一收敛复用。
- **历史快照与冲突合并 Diff 算法升级与降级提示**（`src/utils/diff.ts`, `diff.test.ts`, `DiffDegradedBanner.vue`, `SnapshotModal.vue`, `ConflictMergeModal.vue`）：升级为「首尾相同行裁剪 + 显式栈 Patience 唯一行锚点（跳过纯空行）+ 带预算 Myers SES 收尾」，新增 `computeLineDiffResult` / `computeSideBySideBlocksResult` 与 250 轮还原恒等式模糊测试；超预算降级时在快照与冲突视图顶部展示统一警示横幅。
- **统一拖拽手势底层状态机**（`src/utils/pointerGesture.ts`, `usePointerDragStateMachine.ts`, `useCatalogDrag.ts`, `useListDragReorder.ts`, `MobilePunctuationBar.vue`）：收敛三处重复的 pointer/touch 长按、位移/滚动取消、边缘滚动与点击抑制逻辑，并补齐 `useCatalogDrag` 卸载清理与单测。

### 变更与废弃原因
- **正文首行缩进由「写入真实全角空格 `\u3000\u3000`」迁移为「纯视觉 CSS `text-indent: 2em`」**（`novelFormatting.ts`, `novelLayout.ts`, `createEditor.ts`）：原因——消除空白页自动预填空格覆盖占位提示与误触发脏状态的问题，防止编辑时误删半格缩进，并使大纲/笔记与章节共享一致的无侵入纯文本体验；旧稿既有段首空格可通过单篇或目录级「一键排版」一键清理，导出与一键复制仍按选项动态补全角空格。

---

## 2026-12-24 — v1.3.1：全栈架构重构、后端隐藏缺陷修复与历史遗留清理

### 缺陷修复与并发安全加固
- **实现 `book.json` 同步真三路合并**（`storage/mod.rs`, `sync/engine.rs`, `storage/trash.rs`）：新增本机运行态基线 `.paperkite/sync-bases/<bookId>.json`（不参与同步），在 `run_incremental_sync` 全部收敛出口维护基线并在 Case 3B 合并时传入 `Some(&base)`，根治双端离线删除分卷/章节被另一端静默复活的问题；彻底清理回收站书籍时同步删除孤儿基线。
- **补齐 `WorkspaceStore` 三层无环并发写锁**（`storage/{mod,workspace,catalog,outline,note,snapshot,trash}.rs`, `sync/{engine,conflict}.rs`）：引入严格单向加锁顺序（`book_lock -> workspace_lock -> snapshot_lock`，网络 I/O 期间零持锁），防止后台同步/导出与前台保存并发读写 `book.json`/`workspace.json`/`daily-stats.json`/快照 `index.json` 丢更新。
- **修复冲突解决、书包校验、检索替换与笔记导入细节**（`sync/conflict.rs`, `transfer/bundle.rs`, `search/mod.rs`, `storage/catalog.rs`, `storage/snapshot.rs`, `TransferDialog.vue`）：
  - `resolve_conflict` 补齐大纲与笔记的 `pre-conflict-resolve` 快照及 `\r\n`/`\r` 统一行尾规范化，并将章节冲突重算收窄为单书目录扫描；
  - `validate_zip_entry_path` 改为按路径段拒绝 `..`（避免误杀文件名含 `..` 的合法章节），`parse_manifest` 补充 `schemaVersion <= SCHEMA_VERSION` 校验；
  - `replace_in_book` 预编译正则复用并通过内部无自动快照保存路径消除大批量替换产生的冗余 `auto` 快照；
  - `delete_volume(..., delete_chapters: true)` 消除 N+1 次重读/重存 `book.json`；`delete_snapshot_for_target` 改为先原子更新 `index.json` 再删正文文件；补齐 `TransferDialog` 笔记导入成功后自动关闭弹窗。

### 全栈架构重构
- **Rust 后端模块化拆分与去重**：
  - 新增 `src-tauri/src/util.rs` 统一收口 `sha256_hex`、`normalize_line_endings`、`safe_resolve_rel_path` 与摘录截取；`error.rs` 剥离 `Serialize` I/O 副作用，由 `commands/mod.rs` 的 `log_cmd_result` 在 IPC 边界统一记录错误日志；
  - 将 `commands/mod.rs`（1019 行）按业务域拆分为 `system`/`workspace`/`catalog`/`content`/`snapshot`/`trash`/`search`/`transfer`/`sync` 9 个子模块，抽取 `open_directory` helper，并将大体积 `.zip` 书包预览与导入移入 `spawn_blocking`；
  - 将 `sync/engine.rs` 拆出 `sync/merge.rs` 与 `sync/path_filter.rs`；将 `transfer/structured.rs` 拆分为 `transfer/structured/{mod,entities,outlines,notes}.rs` 并去除冲突与分卷/章节大纲导入重复代码及 3 处无用 `_as_markdown` 形参；收敛 `storage/trash.rs` 三处清理逻辑为 `purge_trash_dir_unlocked`。
- **前端核心架构全收口（P1–P6）**：
  - 公共层：新增 `src/utils/{outlineScope,dateFormat,wordCount,mobilePunctuation}.ts`、`src/composables/usePrivacyFocusArbitration.ts`、`src/styles/modal.css` 与 `base.css` 共享 `.pk-drag-ghost`，并将 `CatalogRenumberModal.vue` 样式收敛为 `scoped`；
  - Store 层：将 `src/stores/ui.ts`（1231 行）拆分为 99 行零破坏薄门面 + `src/stores/ui/{storage,useAppearanceSettings,useEditorPreferences,useSidebarViewState,useMobileNavigation}.ts`（隐私纯配置与计算迁入 `src/editor/privacyMode.ts`）；将 `workspace.ts` 总纲/标签操作下沉至 `src/stores/workspace/useOutlineAndTagActions.ts` 并新增 `setError`/`clearError`/`refreshWorkspace`/`setSnapshots`/`applyRestoredChapterContent`/`setChapterOutlineContent` 收口全仓直接写状态；
  - 组件层：抽离 `useAssistPanelModel.ts`、`AssistAppearanceSection.vue` 与 `useSheetDragGesture.ts` 消除 `RightAssistPanel.vue` 与 `MobileBottomSheet.vue` 双端逻辑重复；将 `TransferDialog.vue` 拆分为 `transferHelpers.ts` + `Transfer{ExportPanel,ImportPanel,PreviewList}.vue`；将 `resolveSubsetMoveIndices` 迁入 `listReorder.ts`，抽离 `useTaggedListSidebar.ts` 与 `src/styles/sidebarList.css` 收敛 `EntityListSidebar`/`NoteListSidebar`；将 `OutlineListSidebar.vue` 三视图拆分为 `outline/Outline{Book,Volume,Chapter}Group.vue`。

### 变更与废弃清理
- **移除 `save_export_file` IPC 命令**（`commands/`, `lib.rs`, `src/api/tauri.ts`, `docs/interfaces.md`，IPC 总数由 79 精简为 78）：原因——已全面由支持双端原生选路径的 `export_and_save` 取代，前端 `src/` 零调用。
- **彻底移除 `NoteScope::Global` 与 `global-notes/` 分支**（`models/note.rs`, `storage/{mod,workspace,note,trash}.rs`, `sync/{engine,conflict}.rs`, `src/types/models.ts`）：原因——产品架构明确收敛在单书维度「不做全局笔记」，清理遗留空目录创建与死分支。
- **下线 `src/components/catalog/CatalogContextMenu.vue`**（`CatalogSidebar.vue`）：原因——目录右键菜单已全面迁移至全站统一的 `useContextMenuStore` / `AppContextMenu.vue`，同时消除非 `scoped` 全局 `.ctx-menu` 样式与常驻全局点击监听。

---

## 2026-12-23 — v1.3.0：大纲快照修复、四类列表批量选择与排序模式重构、全站导入导出重构及双端原生选路径

### 缺陷修复
- **修复大纲「历史快照」与「立即留档」报错**（`useWorkspaceTabs.ts`, `OutlineTabEditor.vue`, `snapshot.rs`）：统一经 `outlineScopeToSnapshotTargetId` / `outlineScopeKeyToSnapshotTargetId` 将前端冒号分隔键（`book:` / `vol:` / `chap:`）转换为后端与磁盘规范的下划线目标标识（`book_` / `vol_` / `chap_`），修复总纲/卷纲/章纲快照列表查询、手动留档、读取、恢复与删除全链路。
- **修复章节目录与章纲拖拽时「无卷直属」区域导致列表高度跳动**（`CatalogSidebar.vue`, `OutlineListSidebar.vue`）：章纲取消列表文档流中动态插入的 42px `root-drop-zone`，改为与章节目录统一原位等高替换顶栏（桌面 `40px` / 移动端嵌入 `44px` 或 `46px`），排序模式下预先稳定展示空分卷目标桶，实现 0px 高度抖动。
- **修复移动端点击列表右侧三点菜单时行选中强调延迟与长菜单项折行**（`CatalogSidebar.vue`, `EntityListSidebar.vue`, `OutlineListSidebar.vue`, `NoteListSidebar.vue`, `MobileBookHubView.vue`）：补齐目录三点按钮 `@pointerdown.stop`，通过 `:not(:has(.row-more-btn:active))` 阻断子按钮触发父行 `:active` 缩放，并为四类列表统一引入零延迟状态高亮 class（`.is-menu-target`），菜单弹出即亮、关闭即撤；将移动端书籍页三点菜单 `.more-menu` 改为自适应宽度并禁止换行，同时双端精炼「按序号归位」「一键重编号」「自动编号设置」文案。

### 新增与优化
- **全列表「历史快照」入口与全局模态唤起收口**（`modalLauncher.ts`, `CatalogContextMenu.vue`, `CatalogSidebar.vue`, `OutlineListSidebar.vue`, `NoteListSidebar.vue`, `OutlineTabEditor.vue`, `NoteTabEditor.vue`, `App.vue`）：新增 Pinia `useModalLauncherStore` 统一管理快照与导入导出弹窗唤起；章节、大纲（总纲/卷纲/章纲）、笔记列表右键与移动端行三点菜单全面接入「历史快照」，支持免打开直接浏览与恢复并自动同步已开编辑态。
- **四类列表「批量选择」与「调整顺序」模式重构**（`useListSelection.ts`, `ListBatchActionBar.vue`, `BatchMoveVolumeModal.vue`, `BatchTagModal.vue`, `useCatalogDrag.ts`, `useListDragReorder.ts`, `useCatalogActions.ts`, `useBookContentActions.ts`, `workspace.ts`, `CatalogSidebar.vue`, `EntityListSidebar.vue`, `OutlineListSidebar.vue`, `NoteListSidebar.vue`, `MobileBookHubView.vue`）：
  - 移动端关闭常态长按拖拽，改为长按触发「批量选择」；排序统一收敛至各页顶栏三点菜单进入「调整顺序」模式（右侧抓手零延迟拖动）；桌面端保留鼠标直接拖拽排序，并补充顶部三点菜单触发批量选择与排序模式；桌面端章节目录顶栏由 4 个图标收敛为「新建章节 / 新建分卷 + 三点菜单」。
  - 批量选择支持章节目录（分卷一键全选、批量移至分卷/导出/删除）、大纲（总纲导出/删除；卷纲导出/清空；章纲移至分卷/导出/清空）、设定与笔记（批量修改标签/导出/删除），并接入移动端系统返回键优先退出。
- **全站导入导出体系重构与双端原生自选保存路径**（`src-tauri/src/transfer/{mod,chapters,structured,bundle,staging}.rs`, `src-tauri/plugins/paperkite-android-transfer/`, `Cargo.toml`, `commands/mod.rs`, `lib.rs`, `TransferDialog.vue`, `BookshelfPanel.vue`, `AppSelect.vue`, `TrashModal.vue`, `CatalogNumberingPopover.vue`, `SettingsNumberingPage.vue`）：
  - 后端拆分 `transfer/` 四子模块并新增 9 个 IPC（总计 79 个）：支持人类可读 TXT/Markdown（设定采用可读键值对头 + Markdown 正文支持无损导回；大纲与笔记保留元信息头并兼容外部纯文本兜底、冲突策略 `KeepBoth`/`Overwrite`/`Skip` 及未匹配卷纲/章纲自动收归总纲）与无损 `.zip` 便携书包（解压即见可读目录结构，按勾选附带设定/大纲/笔记与封面，主界面导入自动识别 `.txt/.md` 与 `.zip`）。
  - Windows 端引入 `tauri-plugin-dialog` 弹系统「另存为」并记住上次目录（`.paperkite/export-prefs.json`）；Android 端新建独立原生插件 `tauri-plugin-paperkite-android-transfer` 调用系统 SAF（`ACTION_CREATE_DOCUMENT`）流式拷贝保存，零敏感权限。
  - 前端新建统一 `TransferDialog.vue` 取代原 `TransferModal.vue` 与书架内联导入弹窗，全站残留原生 `<select>` 全面替换为自定义 `AppSelect.vue`；各处入口按「大厅管整书、书内四页管本模块与单项/分卷」完全对称接线。

### 变更与移除说明
- **移除「常用功能」中的【导入导出】入口**（`ui.ts`, `RightAssistPanel.vue`, `MobileBottomSheet.vue`）：导入导出已按模块精确收口至书架与四页三点菜单，常用功能旧缓存自动清洗 `"transfer"` 项。
- **移除旧 `TransferModal.vue`、桌面左侧窄栏底部旧「导出」按钮及移动端书籍详情页顶栏「编辑书名与简介 / 更换封面 / 恢复默认封面」菜单项**（`DesktopBookWorkspace.vue`, `MobileBookHubView.vue`）：统一由 `TransferDialog.vue` 与四页对称三点菜单承接，书名简介与封面仍可通过顶部信息横卡快捷图标或大厅书架书籍菜单编辑。

---

## 2026-12-23 — v1.2.1：安卓原生 WindowInsets IME 软键盘避让修复

### 缺陷修复
- **根治 Android 15/16 Edge-to-Edge 机型软键盘遮挡正文与标点栏不上移问题**（`src-tauri/plugins/paperkite-android-ime/`, `PaperkiteAndroidNavPlugin.kt`, `src-tauri/Cargo.toml`, `src-tauri/src/lib.rs`, `index.html`, `useAndroidImeState.ts`, `useAndroidImeState.test.ts`, `MobilePunctuationBar.vue`）：
  - 新增独立原生插件 `tauri-plugin-paperkite-android-ime`（并从 `paperkite-android-nav` 剥离原软键盘配置以保持单一职责）：Android 11+（API 30–36）通过 `WindowCompat.setDecorFitsSystemWindows(window, false)` 与 `ViewCompat.setOnApplyWindowInsetsListener` 直接读取 `WindowInsetsCompat.Type.ime().bottom` 动态收缩 `android.R.id.content` 底部高度，并在透传给 WebView 前消费 `Type.ime()` 及键盘展开时的底部导航栏 Insets（保留顶部状态栏与挖孔安全区），彻底规避废弃的 `SOFT_INPUT_ADJUST_RESIZE` 失效与不同 WebView 版本的二次偏移问题；Android 7–10（API 24–29）保持 `SOFT_INPUT_ADJUST_RESIZE` 原生兼容。
  - 原生桥接同步 `imeOpen` 状态至前端 `useAndroidImeState`（引用计数防跨页过渡竞争），`MobilePunctuationBar.vue` 在原生已避让时抑制 `visualViewport` 叠加并稳定切入 `.keyboard-open` 去除底部安全区留白；`index.html` 补充 `interactive-widget=resizes-content` 视口提示。

---

## 2026-12-23 — v1.2.0：双端隐私模式、全文档历史快照引擎、安卓双抽屉与页面栈对齐及多处体验修复

### 缺陷修复
- **修复安卓端快捷标点栏按下即误触**（`MobilePunctuationBar.vue`）：保留 `@pointerdown.prevent` 防止软键盘收起，将插入触发改为 `pointerup`，并联动检测手指移动距离（`>= 8px`）与容器 `scrollLeft` 滚动变化以拦截横向拖动误触。
- **修复历史快照双端展示与字体问题**（`SnapshotModal.vue`）：
  - 补齐标题单行省略与操作按钮/切换条 `white-space: nowrap; flex-shrink: 0;`，彻底消除安卓端「立即留档」「与当前稿件差异对比」按钮单字换行。
  - 将快照全文预览从 `<pre>` 改为 `<div>` 并与差异对比区统一使用 `var(--editor-font-family)`，解决电脑端字体割裂；新增差异摘要栏提示「内容完全一致」或增删行数，打开弹窗时主动调用 `list_snapshots` 刷新列表，补齐 `pre-sync`（「同步前备份」）与 `pre-conflict-resolve`（「冲突解决前备份」）中文映射。
- **修复左抽屉二级页切换空白闪屏**（`MobileLeftDrawer.vue`, `base.css`）：移除原 `pk-subslide` 的 `mode="out-in"` 卸载切换，改为底层列表常驻 + 绝对定位二级详情叠层纯右进右出滑动画（`.pk-drawer-detail-*`）。
- **修复桌面端切至大纲/笔记时常用功能误操作上一章**（`RightAssistPanel.vue`, `DesktopBookWorkspace.vue`）：按当前活动文档上下文动态分发一键复制、一键排版、历史快照并实时统计当前文档字数与出场设定，不适用项自动置灰禁用。

### 新增与优化
- **全文档历史快照引擎重构与性能压缩**（`src-tauri/Cargo.toml`, `storage/{mod,snapshot,outline,catalog,note,trash}.rs`, `search/mod.rs`, `sync/engine.rs`, `commands/mod.rs`, `lib.rs`, `src/api/tauri.ts`, `SnapshotModal.vue`, `App.vue`）：
  - 抽象统一 `SnapshotTarget`（章节 / 大纲 / 本书笔记），接入大纲与笔记保存自动留档、批量替换前备份与同步覆写前备份；新增 `delete_snapshot` IPC（总计 70 个命令）支持单条手动删除。
  - 分离单目录元信息索引 `index.json` 消除存盘与列表读取时的全量正文反序列化，引入纯 Rust `flate2` 对新快照启用透明 gzip 压缩（`.json.gz`，兼容旧 `.json`）。
  - 拆分每文档「手动留档 20 条 + 自动/系统备份 30 条」独立配额滚动淘汰；前端顶部新增「全部 / 手动留档 / 自动备份」三段筛选与配额计数；回收站彻底清理及删除总纲/分卷时联动清除 `.paperkite/snapshots/` 孤儿目录；移动端重构为「列表页 → 右进右出详情子页」两级交互并接入系统返回键逐级回退。
- **安卓端大纲/笔记全屏写作页对齐正文、移动端页面栈与四页三点菜单补全**（`ui.ts`, `workspace.ts`, `MobileLeftDrawer.vue`, `MobileDrawerChapterPreview.vue`, `useMobileEdgeSwipe.ts`, `MobileBottomSheet.vue`, `MobileChapterEditorView.vue`, `MobileBookWorkspace.vue`, `CatalogSidebar.vue`, `BookSearchSidebar.vue`, `OutlineTabEditor.vue`, `NoteTabEditor.vue`, `EntityTabEditor.vue`, `dialog.ts`, `AppConfirmDialog.vue`）：
  - 抽离独立 `MobileLeftDrawer.vue` 与 `useMobileEdgeSwipe.ts` 供章节、大纲与笔记全屏页复用；左抽屉点击任意章节/大纲/笔记/设定条目统一先进入抽屉二级页（新增轻量章节预览），二级页三点菜单新增「在主编辑页打开」将目标页压入 `mobileBookPageStack` 移动端页面栈，返回与系统返回键支持逐级出栈。
  - 安卓端大纲与笔记全屏页补齐与正文对齐的顶栏（标题/字数保存态/撤销重做/同步/三点菜单）、底部快捷标点栏与下抽屉；章节正文顶栏同步按钮右侧新增三点菜单（重命名章节 / 移至分卷 / 历史快照 / 删除本章），大纲、笔记与设定三点菜单同步补齐重命名总纲、历史快照与查看出场章节；`AppConfirmDialog` 新增 `dialog.prompt` 承接全站重命名输入。
  - `NoteTabEditor.vue` 正文区升级为 CodeMirror 6 轻量变体（`NovelEditor variant="note"`），大纲与笔记排版样式跟随全局外观字体/字号/行距/段距变量。
- **隐私模式聚焦/非聚焦淡色强度分离**（`ui.ts`, `ui.test.ts`, `PrivacyModePanel.vue`）：将单一「隐身强度」拆分为「聚焦区变淡强度」与「非聚焦区变淡强度」两个同刻度 `0%–100%` 独立滑块（`0%` 原色、`100%` 降至 `1%` 前景混色，几乎与背景完全相同），并自动兼容迁移旧版 `fadeIntensity` 配置。
- **设置 - 编辑器与排版增加实时正文示例**（`SettingsEditorPage.vue`, `SettingsMePanel.vue`）：在排版设置卡片下方新增不吸附、严格脱敏的实时正文排版示例区，完整响应字体、字号、行距、段距、版心宽度、首行缩进与段间空行，并适度放宽该子页桌面容器宽度以直观呈现版心变化。

---

## 2026-12-22 — v1.1.2：软件图标焕新、标签别名交互升级、书架导出入口与 P1 架构重构

### 缺陷修复
- **修复版本更新说明不支持 Markdown 渲染**（`SettingsAboutPage.vue`）：将更新日志由 `<pre>` 纯文本展示切换为 `renderSafeMarkdown` 安全渲染，补齐标题、列表、粗体、代码与引用排版样式，并拦截内部 `http(s)` 链接点击以通过外部浏览器安全打开。
- **修复 Android 端点击下载更新包与外链失败及 WebView 剪贴板复制失败**（`src-tauri/Cargo.toml`, `lib.rs`, `commands/mod.rs`, `clipboard.ts`, `SettingsAboutPage.vue`, `TransferModal.vue`, `MobileBottomSheet.vue`, `RightAssistPanel.vue`）：接入 Tauri v2 官方 `tauri-plugin-opener` 统一全平台 `open_external_url` 实现，Android 端点击「下载安装包」「查看发布页」或更新说明外链可直接拉起系统浏览器；新增 `copyTextToClipboard` 封装（含 `textarea` + `execCommand("copy")` 兜底）并统一替换全站剪贴板写入调用。

### 新增与优化
- **双端正文「隐私模式」与持久化升级**（`src/editor/privacyMode.ts`, `src/editor/privacyMode.test.ts`, `createEditor.ts`, `NovelEditor.vue`, `PrivacyModePanel.vue`, `ui.ts`, `ui.test.ts`, `base.css`, `RightAssistPanel.vue`, `MobileBottomSheet.vue`, `DesktopBookWorkspace.vue`, `MobileChapterEditorView.vue`, `MobilePunctuationBar.vue`, `App.vue`）：
  - 新增独立 CodeMirror 6 隐私焦点扩展，支持「淡色隐身」（按强度平滑混色降低对比度）与「景深模糊」（非焦点高斯模糊）双子模式独立开关与 1–100% 强度调节，可单独开启或同时叠加，兼容三套预设主题与中文 IME 输入保护。
  - 提供「当前行 / 当前+上行 / 当前句 / 当前段」四档焦点可见范围，非空选区自动并入清晰区；开启后对正文画布全保护（正文主体、内嵌「章纲」、页内大标题、安卓顶栏标题与电脑章节标签标题）并自动屏蔽正文词库高亮、桌面悬浮卡与移动端底部角色胶囊。
  - 双端「常用功能」新增「隐私模式」并复用二级设置子面板实时预览（电脑端位于右侧辅助栏零遮挡预览；安卓端位于下抽屉内并将上方遮罩淡化为透明）；隐私模式总开关及参数与「纯净模式」均持久化保存（「专注模式」保持仅当前会话生效）。
- **安卓端正文下抽屉统一高度、手势自由缩放与三页签滑动动画**（`MobileBottomSheet.vue`, `MobileBookWorkspace.vue`, `base.css`, `ui.ts`）：
  - 统一【常用】【出场】【外观】三页签与隐私子面板的抽屉外框高度，消除切换跳动；支持拖拽顶部把手在 `34vh–80vh` 区间自由调高停驻，拖拽低于下限阈值或快速下甩时自动平滑关闭。
  - 为顶部选项卡新增平滑移动高亮滑块，内容区接入方向感知左右滑动过渡动画（仅点击页签切换，避免与外观/隐私横向滑块手势冲突）；系统返回键支持先退出隐私子面板再关闭下抽屉。
- **双端软件图标焕新与去黑底适配**（`src-tauri/icons/*`, `src/assets/app-icon.png`, `SettingsAboutPage.vue`）：
  - 基于新纸鸢钢笔源图完成边缘去黑底与亚像素抗锯齿处理，生成全平台透明圆角图标（Windows `.ico` / 桌面 PNG / 软件内「关于」页）及暖米白 `#FCF8F1` 满铺无套娃 Android 自适应图标，并清理旧版紫色 SVG 源图。
- **统一 2 秒无感自动保存、新建设定弹窗落盘与设定页零抖动**（`EntityTabEditor.vue`, `NoteTabEditor.vue`, `OutlineTabEditor.vue`, `useChapterDraft.ts`, `CreateItemModal.vue`, `EntityListSidebar.vue`, `DesktopBookWorkspace.vue`, `MobileChapterEditorView.vue`, `ui.ts`）：
  - 设定、大纲、笔记及正文顶部内嵌「章纲」卡片停笔自动保存统一调整为与章节正文一致的 `2000ms`，并移除编辑页与内嵌章纲的保存状态提示（仅保留底栏章节正文保存状态）。
  - 新建设定统一接入 `CreateItemModal` 弹窗输入名称与可选标签后立即落盘并自动进入编辑模式，消除未落盘草稿态。
  - 设定页滚动容器启用 `scrollbar-gutter: stable` 消除切换预览/编辑时的水平抖动，编辑态顶栏与预览态统一显示「设定档案」并锁定顶栏高度消除分割线跳动。
- **全局换行分隔胶囊/灰底圆角矩形标签别名体系、命中蓝底高亮与双端悬浮卡统一**（`tags.ts`, `ChipListEditor.vue`, `SingleLineTagRow.vue`, `NoteTabEditor.vue`, `EntityArchivePreview.vue`, `EntityEditForm.vue`, `EntityPopover.vue`, `MobileEntityPreviewSheet.vue`, `EntityListSidebar.vue`, `NoteListSidebar.vue`, `CreateItemModal.vue`, `TagManagerModal.vue`）：
  - 移除常驻全宽标签栏与顿号分隔，封装通用 `ChipListEditor.vue`：默认展示标签胶囊或灰底微圆角矩形别名（0 项时展示极淡虚线占位块），点击弹出按行分隔的多行编辑浮层（标签附带已有标签点选）；新建弹窗内采用紧凑多行文本框。
  - 设定编辑页、设定预览页、正文悬浮卡、移动端底部预览抽屉 4 处别名统一展示为灰底微圆角矩形块（避免外文间隔号歧义），悬浮卡与移动端预览命中别名时直接高亮对应矩形为半透明蓝底，移除冗余「当前命中」文本；设定预览页标签行补齐「标签」前缀与淡蓝强调色，高亮状态徽标另起独立一行；双端正文悬浮卡统一信息顺序为「主设定名 → 别名 → 标签（带「标签」前缀）→ 其他内容」；全站标签胶囊统一为淡蓝强调色。
  - 设定列表副标题改为单行胶囊标签、笔记列表移除正文摘要仅保留单行胶囊标签（新增 `SingleLineTagRow.vue` 动态测宽并折叠溢出项为 `+N` 灰底提示胶囊，桌面悬停查看全部标签、移动端点击弹出轻气泡）。
- **书架卡片新增「导出书籍」入口**（`BookshelfPanel.vue`, `TransferModal.vue`, `LobbyView.vue`, `App.vue`）：
  - 在书架卡片操作菜单新增「导出书籍」项，通过只读 `get_book_tree` 复用现有 `TransferModal` 仅导出模式并由 `App.vue` 统一托管（完整支持 `Esc` 与 Android 返回键关闭）。

### 架构重构与废弃清理
- **CI 发布流水线模块化重构与生命周期防呆**（`.github/workflows/release.yml`, `.github/scripts/{verify-version,bump-version,collect-windows,android-release,publish-release}.mjs`, `.github/scripts/ci-scripts.test.ts`, `package.json`, `AGENTS.md`）：
  - 将原先散落在 `release.yml` 中的内联 `node -e` / `bash` / `pwsh` 业务逻辑全部抽离为独立可测 ESM 模块，`release.yml` 精简为纯编排层（由 317 行缩减至 196 行），`verify` 阶段自动对全部 `.github/scripts/*.mjs` 执行语法检查；新增一键版本同步脚本 `npm run version:bump -- <X.Y.Z|patch|minor|major>`（支持 `--dry-run`）自动同步五处版本号并闭环自检。
  - 修复 `src-tauri/tauri.conf.json` 缺失 `version` 字段导致 Tauri CLI 跳过生成 `tauri.properties`（进而使 Android APK 静默回退 `versionName=1.0`、`versionCode=1`）的问题：`tauri.conf.json` 补齐 `version` 并纳入 `verify-version.mjs` 强制一致性校验，同步将 `tauri.properties` 校验移至 `tauri android build` 之后并新增最终 APK 的 `aapt2 dump badging` 端到端元数据校验（包名、`versionName`、`versionCode`）、Android 工具链稳定版优先筛选、部分签名密钥配置即刻报错以及 `verify-version.mjs` 全 `src/` 目录硬编码版本扫描；CI 自动化单测扩展至 27 项。
- **拆分 `EntityTabEditor.vue` 与 `SettingsMePanel.vue`**：`EntityTabEditor.vue` 拆分为 `entity/EntityArchivePreview.vue`、`entity/EntityEditForm.vue` 与轻量外层容器；`SettingsMePanel.vue` 拆分为 `settings/Settings{Appearance,Editor,Numbering,Storage,About}Page.vue` 与共享样式，保持视觉与行为零回归。
- **收敛目录与大纲调序/移卷重复逻辑**（`useCatalogActions.ts`, `useCatalogActions.test.ts`, `CatalogSidebar.vue`, `OutlineListSidebar.vue`）：将 `moveVolumeOrder`、`moveChapterOrder`、`moveChapterToVolume` 统一收口至 `applyCatalogReorder` 并补齐单测，移除两侧边栏重复实现及旧版漏排原卷顺序的问题。
- **移除 `parseDunhaoList` / `joinDunhaoList`**（`src/utils/tags.ts`）：原因——标签与别名全面切换为无标点歧义的按行分隔（`parseLineList` / `joinLineList`），且持久化层已为字符串数组 `string[]`，无需保留顿号解析逻辑。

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

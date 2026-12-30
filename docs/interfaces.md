# 接口与数据 Schema 台账 (Interfaces)

> 本文件仅记录**现行有效且已落地**的数据 Schema、核心抽象与 Tauri IPC 命令契约。架构协议与防踩坑不变量见 [design.md](design.md)。

---

## 1. 数据 Schema 契约（`schemaVersion: 1`）

| 文件路径模式 | 类型与源码位置 | 关键字段摘要 |
| :--- | :--- | :--- |
| `workspace.json` | `WorkspaceIndex` (`src-tauri/src/models/workspace.rs`) | `schemaVersion`, `books[]` (`id`, `title`, `status`, `updatedAt`, `order`, `totalWords`, `coverPath?`), `extensions` |
| `profile.json`, `assets/avatar.*`, `books/<bookId>/cover.*` | `AuthorProfile` / `AuthorProfileView` (`src-tauri/src/models/workspace.rs`) | 本地作者笔名、签名、头像与书籍封面资产（纳入 WebDAV 同步白名单） |
| `books/<bookId>/book.json` | `BookMeta` (`src-tauri/src/models/book.rs`) | `schemaVersion`, `id`, `title`, `author`, `summary`, `status`, `volumes[]`, `bookOutlines[]`, `entityTagOrder[]`, `noteTagOrder[]`, `chapters[]` (`volumeId?`, `format`, `wordCount`, `hasConflict` 本地实时派生不落盘), `extensions`（含可选单书 `numbering`） |
| `books/<bookId>/chapters/<chapterId>.txt` | UTF-8 纯文本 (`LF`) | 无格式标记纯文本正文（编辑态采用纯视觉首行缩进，导出/复制按选项动态补全角空格） |
| `books/<bookId>/outlines/{book_*,vol_*,chap_*}.md` | `OutlineScope` (`src-tauri/src/models/book.rs`) | 三级大纲（`Book { outlineId }` / `Volume { volumeId }` / `Chapter { chapterId }`）Markdown 文本 |
| `books/<bookId>/entities/<entityId>.json` | `EntityCard` (`src-tauri/src/models/entity.rs`) | `schemaVersion`, `id`, `icon`, `name`, `aliases[]`, `highlightEnabled`, `colorToken`, `summaryFields[]`, `detailMarkdown`, `tags[]`, `order?`, `extensions` |
| `books/<bookId>/notes/<noteId>.json` | `NoteItem` (`src-tauri/src/models/note.rs`) | `schemaVersion`, `id`, `scope`（仅 `Book`）, `bookId`, `title`, `tags[]`, `order?`, `content`, `extensions` |
| `books/<bookId>/stats/daily-stats.json` | `DailyStatsLog` (`src-tauri/src/models/stats.rs`) | `schemaVersion`, `entries[]` (`date`, `netWords`, `totalWords`, `activeSeconds`), `extensions` |
| `books/<bookId>/**/*.conflict.<tag>.<ts>.*` | `ConflictItem` / `ConflictResolutionChoice` / `SyncTextDocTarget` (`src-tauri/src/sync/{conflict,path_filter}.rs`) | 严格冻结同步冲突副本（不上传云端，同毫秒递增防碰撞）：边界统一解析为强类型 `SyncTextDocTarget`（`profile.json` 归入 `kind: "other"`）；本地主文件不动且 6 类业务删除入口源头禁删；附带 `itemTitle`、`targetMissing`、`localError`、`remoteError`、`canAdoptLocal`、`canAdoptRemote`，支持完整二选一（`local`/`remote`，章/纲/设/笔四类弃选侧自动进 `pre-conflict-resolve` 快照、全部 JSON 元数据拒降级且最后一份解决后对齐基线）及仅双侧全禁（`!canAdoptLocal && !canAdoptRemote`）时的无 `.bak`/不推基线清理脱困 |
| `.paperkite/snapshots/config.json` | `SnapshotConfig` (`src-tauri/src/storage/snapshot.rs`) | `schemaVersion`, `autoIntervalMins`（`0`/`1`/`3`/`5`/`10`/`15`/`30`，默认 `5`，`0` 仅关日常定时自动快照，仅本机） |
| `.paperkite/snapshots/<bookId>/{<chapterId>, outlines/<scopeKey>, notes/<noteId>, entities/<entityId>}/{index.json, <snapId>.json.gz}` | `SnapshotIndex` / `SnapshotRecord` / `EntitySnapshotPayload` (`src-tauri/src/storage/snapshot.rs`) | 全文档（章节/大纲/笔记/设定卡）本地快照：元信息索引 + gzip 压缩正文（兼容旧 `.json`），手动/系统保护/自动三桶独立配额隔离与先提交索引后删旧文件 |
| `trash/<trashId>/meta.json` | `TrashItem` (`src-tauri/src/storage/trash.rs`) | `schemaVersion`, `id`, `kind` (`Book`/`Chapter`/`Entity`/`Note`), `title`, `bookId?`, `deletedAt` |
| `.paperkite/trash-config.json` | `TrashConfig` (`src-tauri/src/storage/trash.rs`) | `schemaVersion`, `autoPurgeDays`（`0`/`7`/`15`/`30`/`90`，默认 `30`，仅本机） |
| `.paperkite/export-prefs.json` & `<appDataDir>/exports-staging/` | `ExportPrefs` (`src-tauri/src/transfer/staging.rs`) | `schemaVersion`, `lastExportDir?`（桌面端上次导出目录）与双端导出临时暂存目录（仅本机） |
| `*.paperkite.zip` 内 `manifest.json` | `BundleManifest` (`src-tauri/src/transfer/bundle.rs`) | `schemaVersion`, `format` (`"paperkite-book-bundle"`), `book`, `volumes[]`, `chapters[]`, `bookOutlines[]`, `volumeOutlines[]`, `chapterOutlines[]`, 可选 `coverEntry` / `entitiesJsonEntry` / `notesJsonEntry` |
| `<appDataDir>/logs/paperkite.log*` | `AppLogger` / `LogInfo` (`src-tauri/src/logging.rs`) | 独立滚转运行错误日志（硬上限 `4 MiB`，自动脱敏与滑动去重，仅本机） |
| `<appDataDir>/fonts/{meta.json, custom-font-<ulid>.{ttf,otf,woff2}}` | `CustomFontInfo` / `PickCustomFontCandidateResult` (`src-tauri/src/storage/font.rs`) | `schemaVersion`, `displayName`, `fileName`, `format`, `sizeBytes`, `updatedAt`, `extensions`（SFNT/WOFF2 头结构 + 魔术字节校验 + `32 MiB` 上限；先落受控暂存 `.pending-<ulid>.tmp` 校验再经版本化文件名原子重命名提交，严格隔离于工作区与同步） |
| `sync-manifest.json`, `blobs/<sha256>`, `.paperkite/sync-state.json`, `.paperkite/sync-bases/{workspace.json, <bookId>.json}` | `SyncManifest` / `SyncFileEntry` / `LocalSyncState` (`src-tauri/src/models/sync.rs`, `src-tauri/src/sync/config.rs`) | `schemaVersion`, `rev`, `updatedAt`, `files`（含可选内容寻址 `remoteKey?: "blobs/<sha256>"`）, 本机基线、`pendingConflicts`（冲突远端条目精确快照）与退避状态及本地三方合并基线 |
| `.paperkite/sync-config.json` & `.paperkite/device.json` | `SyncConfig` (`src-tauri/src/sync/config.rs`) / `DeviceInfo` (`src-tauri/src/models/sync.rs`) | WebDAV 非敏感连接参数与设备 ID；密码仅存系统安全凭证存储 |

---

## 2. 核心可扩展接口与原语

| 抽象/原语 | 模块路径 | 职责边界 |
| :--- | :--- | :--- |
| `WorkspaceStore`, `atomic_write_*` & `util` | `src-tauri/src/storage/mod.rs`, `src-tauri/src/util.rs` | 三层无环写锁（`book -> workspace -> snapshot`）、路径白名单校验、SHA-256、行尾规范化、原子写盘与启动孤儿文件清扫 |
| `Exporter` / `Importer` & `transfer/*` | `src-tauri/src/transfer/{mod,chapters,bundle,staging}.rs`, `src-tauri/src/transfer/structured/`, `src-tauri/plugins/paperkite-android-transfer/` | 章节/分卷/整书/设定/大纲/笔记流式导入导出（TXT / Markdown / `.zip` 便携书包）、双端原生保存/选文件与失败回滚 |
| `SyncProvider` (`WebDavProvider`), `CredentialStore` & Android 插件 | `src-tauri/src/sync/`, `src-tauri/plugins/paperkite-{keystore,android-nav,android-ime,android-transfer}/` | WebDAV 清单增量同步、安全清空与占用查询、三路合并、冲突管理、系统安全凭证存储及 Android 原生返回/IME/SAF 桥接 |
| `EntityMatcher`, `EditorExtensionRegistry`, `useAutoSaveController`, `useOperationLockStore`, `AppModalShell`, `AppDialogFrame` / `AppDialogPortal`, `AppWorkflowShell`, `AppStateNotice`, `UnifiedLineDiffViewer`, `readableContent`, `SettingsSelectRow` / `SettingsSwitchRow`, `useGlobalSearch`, `useDrawerSwipeGesture` | `src/editor/{entityMatcher,extensions}.ts`, `src/composables/{useAutoSaveController,useGlobalSearch,useDrawerSwipeGesture}.ts`, `src/stores/{workspace,operationLock}.ts`, `src/components/common/{AppModalShell,AppDialogFrame,AppDialogPortal,AppWorkflowShell,AppStateNotice,UnifiedLineDiffViewer}.vue`, `src/utils/{lineDiffRows,readableContent}.ts`, `src/components/lobby/settings/Settings{Select,Switch}Row.vue` | 词库高亮匹配、编辑器扩展注册、全局统一自动保存与 Flush 注册表、全屏操作锁定遮罩、行为/标准/工作流三层浮层外壳与传送过渡包装、空态/加载/提示原语、单栏折叠行级 Diff 与设定/笔记/作者资料中文可读格式化器、通用设置行、全库检索竞态状态机及移动端跟手滑出关闭手势 |

---

## 3. Tauri IPC Commands 清单（104 个）

> 前端统一经 `src/api/tauri.ts` 调用；Rust 按业务域拆分在 `src-tauri/src/commands/*.rs` 并注册于 `src-tauri/src/lib.rs`（I/O、检索、同步与导入导出命令统一经 `async + spawn_blocking` 离主线程），命令边界统一记录错误日志并序列化为 `{ code, message }`；启动进入降级保护态时所有业务命令均由 `StartupHealth::ensure_healthy()` 硬拦截（返回 `STARTUP_DEGRADED`），仅放行启动诊断、索引重建、救援目录、日志、官方更新/外链与临时暂存清理相关命令。

| 分组 | 命令名 | 职责摘要 |
| :--- | :--- | :--- |
| **System & Logging** | `get_app_info`, `get_startup_status`, `rebuild_workspace_index`, `open_workspace_folder`, `check_app_update`, `download_and_install_update`, `open_external_url`, `write_client_log`, `get_log_info`, `clear_logs`, `open_logs_folder` | 应用信息、启动健康与损坏索引自救、目录打开、GitHub 官方更新检查与校验安装、HTTPS 外链打开、前端上报与本地日志管理 |
| **Custom Font** | `get_custom_font_info`, `pick_custom_font_candidate`, `read_custom_font_bytes`, `commit_custom_font_import`, `discard_custom_font_import`, `clear_custom_font` | 双端本机自定义字体「先校验再落盘」全流程（选文件与结构校验入受控 `.pending-<ulid>.tmp` 暂存、经 `tauri::ipc::Response` 直传前端 `FontFace.load()` 验证、通过后原子重命名提交、失败即丢弃清理不毁旧字体，零 CSP 放宽）与移除 |
| **Workspace & Profile** | `get_workspace`, `create_book`, `update_book`, `delete_book`, `reorder_books`, `set_book_cover`, `read_asset_data_url`, `get_author_profile`, `save_author_profile`, `get_workspace_stats` | 工作区与书籍 CRUD/排序、封面与作者资料读写、全书库字数统计 |
| **Catalog & Chapter** | `get_book_tree`, `create_volume`, `update_volume`, `delete_volume`, `create_chapter`, `update_chapter_meta`, `reorder_catalog`, `delete_chapter`, `read_chapter`, `save_chapter`, `get_daily_stats` | 卷章目录树管理、正文原子读写、自动快照与每日字数流水 |
| **Outline** | `create_book_outline`, `update_book_outline`, `delete_book_outline`, `reorder_book_outlines`, `read_outline`, `save_outline` | 多总纲 CRUD/排序及总纲 / 卷纲 / 章纲正文读写 |
| **Entity** | `list_entities`, `save_entity`, `reorder_entities`, `delete_entity`, `find_entity_appearances` | 设定卡 CRUD/排序与全书出场章节反查 |
| **Note** | `list_notes`, `save_note`, `reorder_notes`, `delete_note` | 本书独立笔记 CRUD（全局排序与标签分组） |
| **Snapshot** | `list_snapshots`, `read_snapshot`, `create_manual_snapshot`, `create_system_snapshot`, `restore_snapshot`, `delete_snapshot`, `get_snapshot_config`, `set_snapshot_config` | 全文档（含设定卡）快照列表、读取解压、手动/系统留档、恢复前兜底、单条删除与本机自动备份间隔配置 |
| **Trash** | `list_trash`, `restore_trash_item`, `purge_trash_item`, `empty_trash`, `get_trash_config`, `set_trash_config` | 软删除回收站查看/还原/清理与保留天数配置 |
| **Search & Transfer** | `search_workspace`, `search_book`, `replace_in_book`, `preview_import_txt`, `execute_import_txt`, `import_txt_as_new_book`, `export_book`, `export_and_save`, `pick_import_file`, `preview_import_book_bundle`, `execute_import_book_bundle`, `preview_import_book_bundle_path`, `execute_import_book_bundle_path`, `discard_staged_import_file`, `preview_import_entities`, `execute_import_entities`, `preview_import_outlines`, `execute_import_outlines`, `preview_import_notes`, `execute_import_notes` | 全库/书内检索与批量替换、正则分章建书、双端原生路径流式导入导出（TXT/MD/整书 `.zip`）与结构化资料导入 |
| **Sync & Conflict** | `get_sync_config`, `save_sync_config`, `test_sync_connection`, `trigger_sync`, `prepare_sync_plan`, `get_pending_sync_item_detail`, `commit_sync_plan`, `export_pending_sync_zip`, `cancel_sync_plan`, `get_sync_status`, `reset_sync_baseline`, `prune_remote_blobs`, `clear_remote_sync_data`, `get_remote_storage_usage`, `list_conflicts`, `resolve_conflict`, `discard_conflict` | WebDAV 配置与测试、两阶段增量同步预览/单条读取/确认应用（含远端与本地哈希 `SYNC_PLAN_STALE` 双校验、冲突期 `SYNC_CONFLICTS_PENDING` 硬拦截与状态优先级高于 `pending_pull`、CAS 后落盘与书/卷/章双向联动）/导出变更包/取消切回手动同步（校验 `plan_id` 匹配）、状态查询、基线重置、共用服务端时钟与 5 分钟未来偏差拦截的宽限期历史对象清理与只读 2 请求云端占用查询（返回 `RemoteStorageUsage`）、保留根目录壳子的安全清空云端数据，以及按需冲突列表、完整二选一裁决（`resolve_conflict(conflictId, choice: "local" | "remote")`）与仅双侧全禁的清理脱困（`discard_conflict`，不写 `.bak` 且不推进基线） |

> **Tauri Capabilities 拆分**：`src-tauri/capabilities/default.json` 仅保留跨端共享权限，桌面窗口控制权限收口至 `src-tauri/capabilities/desktop.json`。

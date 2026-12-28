# 接口与数据 Schema 台账 (Interfaces)

> 本文件仅记录**现行有效且已落地**的数据 Schema、Rust 核心抽象 Trait 与 Tauri IPC 命令契约。

---

## 1. 数据 Schema 契约（`schemaVersion: 1`）

| 文件路径模式                                                                                                            | 类型与源码位置                                                                                            | 关键字段摘要                                                                                                                                                                                                                                |
| :---------------------------------------------------------------------------------------------------------------- | :------------------------------------------------------------------------------------------------- | :------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `workspace.json`                                                                                                  | `WorkspaceIndex` (`src-tauri/src/models/workspace.rs`)                                             | `schemaVersion`, `books[]` (`id`, `title`, `status`, `updatedAt`, `order`, `totalWords`, `coverPath?`), `extensions`                                                                                                                  |
| `profile.json`, `assets/avatar.*`, `books/<bookId>/cover.*`                                                       | `AuthorProfile` / `AuthorProfileView` (`src-tauri/src/models/workspace.rs`)                        | 本地作者笔名、签名、头像与书籍封面资产（纳入 WebDAV 同步白名单）                                                                                                                                                                                                  |
| `books/<bookId>/book.json`                                                                                        | `BookMeta` (`src-tauri/src/models/book.rs`)                                                        | `schemaVersion`, `id`, `title`, `author`, `summary`, `status`, `volumes[]`, `bookOutlines[]`, `entityTagOrder[]`, `noteTagOrder[]`, `chapters[]` (`volumeId?`, `format`, `wordCount`, `hasConflict` 本地实时派生不落盘), `extensions`（含可选单书 `numbering`） |
| `books/<bookId>/chapters/<chapterId>.txt`                                                                         | UTF-8 纯文本 (`LF`)                                                                                   | 无格式标记极致纯文本正文（编辑态采用纯视觉首行缩进，导出/复制按选项动态补全角空格），经 `atomic_write_bytes` 原子写入                                                                                                                                                                      |
| `books/<bookId>/outlines/{book_*,vol_*,chap_*}.md`                                                                | `OutlineScope` (`src-tauri/src/models/book.rs`)                                                    | 三级大纲（`Book { outlineId }` / `Volume { volumeId }` / `Chapter { chapterId }`）Markdown 文本                                                                                                                                               |
| `books/<bookId>/entities/<entityId>.json`                                                                         | `EntityCard` (`src-tauri/src/models/entity.rs`)                                                    | `schemaVersion`, `id`, `icon`, `name`, `aliases[]`, `highlightEnabled`, `colorToken`, `summaryFields[]`, `detailMarkdown`, `tags[]`, `order?`, `extensions`                                                                           |
| `books/<bookId>/notes/<noteId>.json` | `NoteItem` (`src-tauri/src/models/note.rs`) | `schemaVersion`, `id`, `scope`（仅 `Book`）, `bookId`, `title`, `tags[]`, `order?`, `content`, `extensions` |
| `books/<bookId>/stats/daily-stats.json` | `DailyStatsLog` (`src-tauri/src/models/stats.rs`) | `schemaVersion`, `entries[]` (`date`, `netWords`, `totalWords`, `activeSeconds`), `extensions` |
| `books/<bookId>/**/*.conflict.<tag>.<ts>.*` | `ConflictItem` (`src-tauri/src/sync/conflict.rs`) | 同步冲突副本（不上传云端），保留较新版为主文件，附带 `targetMissing` 与 `readError` 标记，支持 Diff 合并（解决前生成快照并校验父书存活）或经 `discard_conflict` 直接丢弃 |
| `.paperkite/snapshots/<bookId>/{<chapterId>, outlines/<scopeKey>, notes/<noteId>}/{index.json, <snapId>.json.gz}` | `SnapshotIndex` / `SnapshotRecord` (`src-tauri/src/storage/snapshot.rs`) | 全文档（章节/大纲/笔记）本地快照：`index.json` 独立元信息索引 + `flate2` gzip 压缩正文（兼容旧 `.json`），每文档手动 20 份 + 自动/系统 30 份独立配额 |
| `trash/<trashId>/meta.json` | `TrashItem` (`src-tauri/src/storage/trash.rs`) | `schemaVersion`, `id`, `kind` (`Book`/`Chapter`/`Entity`/`Note`), `title`, `bookId?`, `deletedAt` |
| `.paperkite/trash-config.json` | `TrashConfig` (`src-tauri/src/storage/trash.rs`) | `schemaVersion`, `autoPurgeDays`（`0`/`7`/`15`/`30`/`90`，默认 `30`，仅本机） |
| `.paperkite/export-prefs.json` & `<appDataDir>/exports-staging/` | `ExportPrefs` (`src-tauri/src/transfer/staging.rs`) | `schemaVersion`, `lastExportDir?`（桌面端上次导出目录记忆）与双端导出临时暂存目录（仅本机） |
| `*.paperkite.zip` 内 `manifest.json` | `BundleManifest` (`src-tauri/src/transfer/bundle.rs`) | `schemaVersion`（校验 `<= SCHEMA_VERSION`）, `format` (`"paperkite-book-bundle"`), `book`, `volumes[]`, `chapters[]`, `bookOutlines[]`, `volumeOutlines[]`, `chapterOutlines[]`, 可选 `coverEntry` / `entitiesJsonEntry` / `notesJsonEntry` |
| `<appDataDir>/logs/paperkite.log*` | `AppLogger` / `LogInfo` (`src-tauri/src/logging.rs`) | 独立运行错误日志（`1 MiB` × 4 份硬上限 `4 MiB`，截断 + 10s 去重，仅本机） |
| `sync-manifest.json`, `blobs/<sha256>`, `.paperkite/sync-state.json`, `.paperkite/sync-bases/{workspace.json, <bookId>.json}` | `SyncManifest` / `SyncFileEntry` / `LocalSyncState` (`src-tauri/src/models/sync.rs`, `src-tauri/src/sync/config.rs`, `src-tauri/src/storage/mod.rs`) | `schemaVersion`, `rev`, `updatedAt`, `files`（含可选内容寻址 `remoteKey?: "blobs/<sha256>"`）, 本机基线与退避状态，以及工作区与按书保存的三方合并基线 |
| `.paperkite/sync-config.json` & `.paperkite/device.json`                                                          | `SyncConfig` / `DeviceInfo` (`src-tauri/src/sync/config.rs`)                                       | WebDAV 连接参数（不含密码）与设备 ID；密码仅存系统凭证库                                                                                                                                                                                                     |

---

## 2. 核心可扩展接口与原语

| 抽象/原语 | 模块路径 | 职责与实现 |
| :--- | :--- | :--- |
| `WorkspaceStore`, `atomic_write_*` & `util` | `src-tauri/src/storage/mod.rs`, `src-tauri/src/util.rs` | 三层无环并发写锁（`book -> workspace -> snapshot`）、安全相对路径解析、SHA-256、行尾规范化、临时文件 → `sync_all` → 原子重命名替换 |
| `Exporter` (`TxtExporter` / `MarkdownExporter`) & `transfer/*` | `src-tauri/src/transfer/{mod,chapters,bundle,staging}.rs`, `src-tauri/src/transfer/structured/{mod,entities,outlines,notes}.rs`, `src-tauri/plugins/paperkite-android-transfer/` | 单章/分卷/批量章节（`ExportScope::Chapters { chapterIds }`）/整书/设定/大纲/笔记导出（TXT / Markdown / `.zip` 无损书包）、staging 临时落盘与双端原生另存为（Windows `tauri-plugin-dialog` + Android SAF 插件） |
| `Importer` (`TextImporter` & structured/bundle importers) | `src-tauri/src/transfer/{chapters,bundle}.rs`, `src-tauri/src/transfer/structured/` | 正则分章导入、`.zip` 书包异步无损预览与建书还原、设定键值对/大纲/笔记结构化及纯文本兜底导入（支持 `KeepBoth`/`Overwrite`/`Skip` 策略） |
| `SyncProvider` (`WebDavProvider`), `CredentialStore` & Android 插件 | `src-tauri/src/sync/{mod,engine,merge,path_filter,conflict,config,webdav,credentials}.rs`, `src-tauri/plugins/paperkite-{keystore,android-nav,android-ime,android-transfer}/` | WebDAV 清单增量同步（`put_manifest` 支持 `If-Match`/`If-None-Match` 乐观锁重试、`list_blobs` 支持 `PROPFIND` 枚举与宽限期安全清理）、防 TOCTOU 复核写入、429 有上限指数退避、`workspace.json`/`book.json` 本地基线字段级真三路合并与冲突管理、桌面 `keyring` / Android Keystore 事务加固安全凭证、系统返回拦截、原生 WindowInsets IME 避让与 SAF 导出 |
| `EntityMatcher`, `EditorExtensionRegistry`, `useAutoSaveController` & `useOperationLockStore` | `src/editor/entityMatcher.ts`, `src/editor/extensions.ts`, `src/composables/useAutoSaveController.ts`, `src/stores/operationLock.ts` | Aho-Corasick 最长词优先匹配、CodeMirror 6 视口装饰层/跨文档状态重置与插件扩展口、前端统一 single-flight 含 `isSuspended` 挂起态自动保存控制器与全五类编辑器全局 Flush 注册表、以及轻量全屏操作锁定遮罩 |

---

## 3. Tauri IPC Commands 清单（84 个）

> 前端统一经 `src/api/tauri.ts` 强类型调用；Rust 按业务域拆分在 `src-tauri/src/commands/{system,workspace,catalog,content,snapshot,trash,search,transfer,sync}.rs` 并统一经 `src-tauri/src/lib.rs` 注册，命令返回边界统一落错日志且错误序列化为 `{ code, message }`。

| 分组 | 命令名 | 职责摘要 |
| :--- | :--- | :--- |
| **System & Logging** | `get_app_info`, `get_startup_status`, `rebuild_workspace_index`, `open_workspace_folder`, `check_app_update`, `download_and_install_update`, `open_external_url`, `write_client_log`, `get_log_info`, `clear_logs`, `open_logs_folder` | 应用信息、启动健康检测与损坏索引重建自救、目录打开、GitHub 检查更新与 Windows 覆盖安装（退出前等待同步空闲）、HTTPS 外部链接校验打开、前端错误上报与本地日志查询/清空/打开 |
| **Workspace & Profile** | `get_workspace`, `create_book`, `update_book`, `delete_book`, `reorder_books`, `set_book_cover`, `read_asset_data_url`, `get_author_profile`, `save_author_profile`, `get_workspace_stats` | 工作区与书籍 CRUD/排序、封面与作者资料资产读写、全书库字数统计 |
| **Catalog & Chapter** | `get_book_tree`, `create_volume`, `update_volume`, `delete_volume`, `create_chapter`, `update_chapter_meta`, `reorder_catalog`, `delete_chapter`, `read_chapter`, `save_chapter`, `get_daily_stats` | 卷章目录树管理、正文原子读写、自动条件快照与每日字数流水 |
| **Outline** | `create_book_outline`, `update_book_outline`, `delete_book_outline`, `reorder_book_outlines`, `read_outline`, `save_outline` | 多总纲 CRUD/排序及总纲 / 卷纲 / 章纲正文读写 |
| **Entity** | `list_entities`, `save_entity`, `reorder_entities`, `delete_entity`, `find_entity_appearances` | 设定卡 CRUD/排序及基于 `aho-corasick` 的全书出场章节反查 |
| **Note** | `list_notes`, `save_note`, `reorder_notes`, `delete_note` | 本书独立笔记 CRUD（支持全局排序与标签分组） |
| **Snapshot** | `list_snapshots`, `read_snapshot`, `create_manual_snapshot`, `create_system_snapshot`, `restore_snapshot`, `delete_snapshot` | 章节/大纲/笔记全文档快照列表（索引加速）、读取解压、手动留档、批量操作前系统快照留档（归入自动配额）、恢复前兜底留档与单条手动删除 |
| **Trash** | `list_trash`, `restore_trash_item`, `purge_trash_item`, `empty_trash`, `get_trash_config`, `set_trash_config` | 软删除回收站查看/还原/清理与本地自动清理保留天数配置 |
| **Search & Transfer** | `search_workspace`, `search_book`, `replace_in_book`, `preview_import_txt`, `execute_import_txt`, `export_book`, `export_and_save`, `preview_import_book_bundle`, `execute_import_book_bundle`, `preview_import_entities`, `execute_import_entities`, `preview_import_outlines`, `execute_import_outlines`, `preview_import_notes`, `execute_import_notes` | 全库检索、书内多命中检索与按勾选文档批量替换、正则分章导入、双端原生路径导出（TXT/MD/整书 `.zip` 书包）以及设定/大纲/笔记结构化导入预览与执行 |
| **Sync & Conflict** | `get_sync_config`, `save_sync_config`, `test_sync_connection`, `trigger_sync`, `get_sync_status`, `reset_sync_baseline`, `prune_remote_blobs`, `list_conflicts`, `resolve_conflict`, `discard_conflict` | WebDAV 配置、连接测试、增量同步、状态查询、本地同步基线重置、云端冗余历史对象宽限期手动清理、冲突列表、Diff 解决与孤立冲突丢弃 |

# 接口与数据 Schema 台账 (Interfaces)

> 本文件仅记录**现行有效且已落地**的数据 Schema、Rust 核心抽象 Trait 与 Tauri IPC 命令契约。

---

## 1. 数据 Schema 契约（`schemaVersion: 1`）

| 文件路径模式 | 类型与源码位置 | 关键字段摘要 |
| :--- | :--- | :--- |
| `workspace.json` | `WorkspaceIndex` (`src-tauri/src/models/workspace.rs`) | `schemaVersion`, `books[]` (`id`, `title`, `status`, `updatedAt`, `order`, `totalWords`, `coverPath?`), `extensions` |
| `profile.json`, `assets/avatar.*`, `books/<bookId>/cover.*` | `AuthorProfile` / `AuthorProfileView` (`src-tauri/src/models/workspace.rs`) | 本地作者笔名、签名、头像与书籍封面资产（纳入 WebDAV 同步白名单） |
| `books/<bookId>/book.json` | `BookMeta` (`src-tauri/src/models/book.rs`) | `schemaVersion`, `id`, `title`, `author`, `summary`, `status`, `volumes[]`, `bookOutlines[]`, `entityTagOrder[]`, `noteTagOrder[]`, `chapters[]` (`volumeId?`, `format`, `wordCount`, `hasConflict`), `extensions`（含可选单书 `numbering`） |
| `books/<bookId>/chapters/<chapterId>.txt` | UTF-8 纯文本 (`LF`) | 无格式标记正文，支持真实全角空格（`\u3000\u3000`）首行缩进，经 `atomic_write_bytes` 原子写入 |
| `books/<bookId>/outlines/{book_*,vol_*,chap_*}.md` | `OutlineScope` (`src-tauri/src/models/book.rs`) | 三级大纲（`Book { outlineId }` / `Volume { volumeId }` / `Chapter { chapterId }`）Markdown 文本 |
| `books/<bookId>/entities/<entityId>.json` | `EntityCard` (`src-tauri/src/models/entity.rs`) | `schemaVersion`, `id`, `icon`, `name`, `aliases[]`, `highlightEnabled`, `colorToken`, `summaryFields[]`, `detailMarkdown`, `tags[]`, `order?`, `extensions` |
| `books/<bookId>/notes/<noteId>.json` | `NoteItem` (`src-tauri/src/models/note.rs`) | `schemaVersion`, `id`, `scope` (`Book`), `bookId`, `title`, `tags[]`, `order?`, `content`, `extensions` |
| `books/<bookId>/stats/daily-stats.json` | `DailyStatsLog` (`src-tauri/src/models/stats.rs`) | `schemaVersion`, `entries[]` (`date`, `netWords`, `totalWords`, `activeSeconds`), `extensions` |
| `.paperkite/snapshots/<bookId>/{<chapterId>, outlines/<scopeKey>, notes/<noteId>}/{index.json, <snapId>.json.gz}` | `SnapshotIndex` / `SnapshotRecord` (`src-tauri/src/storage/snapshot.rs`) | 全文档（章节/大纲/笔记）本地快照：`index.json` 独立元信息索引 + `flate2` gzip 压缩正文（兼容旧 `.json`），每文档手动 20 份 + 自动/系统 30 份独立配额 |
| `trash/<trashId>/meta.json` | `TrashItem` (`src-tauri/src/storage/trash.rs`) | `schemaVersion`, `id`, `kind` (`Book`/`Chapter`/`Entity`/`Note`), `title`, `bookId?`, `deletedAt` |
| `.paperkite/trash-config.json` | `TrashConfig` (`src-tauri/src/storage/trash.rs`) | `schemaVersion`, `autoPurgeDays`（`0`/`7`/`15`/`30`/`90`，默认 `30`，仅本机） |
| `<appDataDir>/logs/paperkite.log*` | `AppLogger` / `LogInfo` (`src-tauri/src/logging.rs`) | 独立运行错误日志（`1 MiB` × 4 份硬上限 `4 MiB`，截断 + 10s 去重，仅本机） |
| `sync-manifest.json` & `.paperkite/sync-state.json` | `SyncManifest` / `LocalSyncState` (`src-tauri/src/models/sync.rs`, `src-tauri/src/sync/config.rs`) | `schemaVersion`, `rev`, `updatedAt`, `files` (`path -> { sha256, updatedAt, size, deleted }`), 本地基线与退避状态 |
| `.paperkite/sync-config.json` & `.paperkite/device.json` | `SyncConfig` / `DeviceInfo` (`src-tauri/src/sync/config.rs`) | WebDAV 连接参数（不含密码）与设备 ID；密码仅存系统凭证库 |

---

## 2. 核心可扩展接口与原语

| 抽象/原语 | 模块路径 | 职责与实现 |
| :--- | :--- | :--- |
| `WorkspaceStore` & `atomic_write_*` | `src-tauri/src/storage/mod.rs` | 路径防穿越校验、临时文件 → `sync_all` → 原子重命名替换 |
| `Exporter` (`TxtExporter` / `MarkdownExporter`) | `src-tauri/src/transfer/mod.rs` | 单章/分卷/整书导出 TXT / Markdown，预留 DOCX / EPUB |
| `Importer` (`TextImporter`) | `src-tauri/src/transfer/mod.rs` | 文本导入与默认/自定义正则分章预览及导入 |
| `SyncProvider` (`WebDavProvider`) & `CredentialStore` | `src-tauri/src/sync/`, `src-tauri/plugins/paperkite-keystore/` | WebDAV 清单增量同步、429 指数退避、三路合并冲突管理、桌面 `keyring` 与 Android Keystore 安全凭证 |
| `EntityMatcher` & `EditorExtensionRegistry` | `src/editor/entityMatcher.ts`, `src/editor/extensions.ts` | Aho-Corasick 最长词优先匹配、CodeMirror 6 视口装饰层与插件扩展口 |

---

## 3. Tauri IPC Commands 清单（70 个）

> 前端统一经 `src/api/tauri.ts` 强类型调用；Rust 注册在 `src-tauri/src/lib.rs`，错误统一序列化为 `{ code, message }`。

| 分组 | 命令名 | 职责摘要 |
| :--- | :--- | :--- |
| **System & Logging** | `get_app_info`, `open_workspace_folder`, `save_export_file`, `check_app_update`, `download_and_install_update`, `open_external_url`, `write_client_log`, `get_log_info`, `clear_logs`, `open_logs_folder` | 应用信息、目录打开、导出落盘、GitHub 检查更新与 Windows 覆盖安装、外部链接打开、前端错误上报与本地日志查询/清空/打开 |
| **Workspace & Profile** | `get_workspace`, `create_book`, `update_book`, `delete_book`, `reorder_books`, `set_book_cover`, `read_asset_data_url`, `get_author_profile`, `save_author_profile`, `get_workspace_stats` | 工作区与书籍 CRUD/排序、封面与作者资料资产读写、全书库字数统计 |
| **Catalog & Chapter** | `get_book_tree`, `create_volume`, `update_volume`, `delete_volume`, `create_chapter`, `update_chapter_meta`, `reorder_catalog`, `delete_chapter`, `read_chapter`, `save_chapter`, `get_daily_stats` | 卷章目录树管理、正文原子读写、自动条件快照与每日字数流水 |
| **Outline** | `create_book_outline`, `update_book_outline`, `delete_book_outline`, `reorder_book_outlines`, `read_outline`, `save_outline` | 多总纲 CRUD/排序及总纲 / 卷纲 / 章纲正文读写 |
| **Entity** | `list_entities`, `save_entity`, `reorder_entities`, `delete_entity`, `find_entity_appearances` | 设定卡 CRUD/排序及基于 `aho-corasick` 的全书出场章节反查 |
| **Note** | `list_notes`, `save_note`, `reorder_notes`, `delete_note` | 本书独立笔记 CRUD（支持全局排序与标签分组） |
| **Snapshot** | `list_snapshots`, `read_snapshot`, `create_manual_snapshot`, `restore_snapshot`, `delete_snapshot` | 章节/大纲/笔记全文档快照列表（索引加速）、读取解压、手动留档、恢复前兜底留档与单条手动删除 |
| **Trash** | `list_trash`, `restore_trash_item`, `purge_trash_item`, `empty_trash`, `get_trash_config`, `set_trash_config` | 软删除回收站查看/还原/清理与本地自动清理保留天数配置 |
| **Search & Transfer** | `search_workspace`, `search_book`, `replace_in_book`, `preview_import_txt`, `execute_import_txt`, `export_book` | 全库检索、书内多命中检索与按勾选文档批量替换、正则分章导入与格式化导出 |
| **Sync & Conflict** | `get_sync_config`, `save_sync_config`, `test_sync_connection`, `trigger_sync`, `get_sync_status`, `list_conflicts`, `resolve_conflict` | WebDAV 配置、连接测试、增量同步、状态查询、冲突列表与 Diff 解决 |

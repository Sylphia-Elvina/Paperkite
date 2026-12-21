# 接口与数据 Schema 台账 (Interfaces)

> 本文件仅记录**现行有效**的数据 Schema、Rust 核心抽象 Trait 与 Tauri IPC 命令契约。  
> **状态说明**：`[已实现]` 表示已在代码中落地；`[骨架就绪]` 表示接口契约/类型已定型、待填业务实现；`[规划中]` 表示待后续阶段实现。

---

## 1. 数据 Schema 契约（`schemaVersion: 1`）

| 文件路径模式 | Rust 类型与源码位置 | 状态 | 关键字段摘要 |
| :--- | :--- | :---: | :--- |
| `workspace.json` | `WorkspaceIndex` (`src-tauri/src/models/workspace.rs`) | `[已实现]` | `schemaVersion`, `books[]` (`BookSummary`: `id`, `title`, `status`, `updatedAt`, `order`, `totalWords`, `coverPath?`), `extensions` |
| `profile.json` & `assets/avatar.*` & `books/<bookId>/cover.*` | `AuthorProfile` / `AuthorProfileView` (`src-tauri/src/models/workspace.rs`) | `[已实现]` | 本地作者笔名/签名/头像与可选书籍封面资产（均已纳入 WebDAV 增量同步白名单） |
| `books/<bookId>/book.json` | `BookMeta` (`src-tauri/src/models/book.rs`) | `[已实现]` | `schemaVersion`, `id`, `title`, `author`, `summary`, `status`, `volumes[]`, `bookOutlines[]` (`BookOutlineMeta`: `id`, `title`, `order`, `updatedAt`), `entityTagOrder[]`, `noteTagOrder[]`, `chapters[]` (`volumeId?`, `format`, `wordCount`, `hasConflict`), `extensions`（含可选单书自动编号覆盖 `numbering`） |
| `books/<bookId>/chapters/<chapterId>.txt` | UTF-8 纯文本 (`LF` 换行) | `[已实现]` | 无内置格式标记；支持真实全角空格（`\u3000\u3000`）首行缩进；经由 `storage::atomic_write_bytes` 原子写入 |
| `books/<bookId>/outlines/{book_*,vol_*,chap_*}.md` | `OutlineScope` (`src-tauri/src/models/book.rs`) | `[已实现]` | 三级大纲（`Book { outlineId }` 多总纲 / `Volume { volumeId }` / `Chapter { chapterId }`）UTF-8 Markdown 文本 |
| `books/<bookId>/entities/<entityId>.json` | `EntityCard` (`src-tauri/src/models/entity.rs`) | `[已实现]` | `schemaVersion`, `id`, `icon`, `name`, `aliases[]`, `highlightEnabled`, `colorToken`, `summaryFields[]`, `detailMarkdown`, `tags[]`, `extensions`（已移除固定分类 `category` 字段，改用图标 + 自定义标签分组） |
| `books/<bookId>/notes/<noteId>.json` | `NoteItem` (`src-tauri/src/models/note.rs`) | `[已实现]` | `schemaVersion`, `id`, `scope` (`Book`), `bookId`, `title`, `tags[]`, `pinned`, `content`, `extensions`（前端已收口全局笔记，后端保留旧文件兼容读取） |
| `books/<bookId>/stats/daily-stats.json` | `DailyStatsLog` (`src-tauri/src/models/stats.rs`) | `[已实现]` | `schemaVersion`, `entries[]` (`date`, `netWords`, `totalWords`, `activeSeconds`), `extensions` |
| `.paperkite/snapshots/<bookId>/<chapterId>/<snapId>.json` | `SnapshotRecord` (`src-tauri/src/storage/snapshot.rs`) | `[已实现]` | `schemaVersion`, `id`, `bookId`, `chapterId`, `createdAt`, `wordCount`, `reason`, `content` |
| `trash/<trashId>/meta.json` | `TrashItem` (`src-tauri/src/storage/trash.rs`) | `[已实现]` | `schemaVersion`, `id`, `kind` (`Book`/`Chapter`/`Entity`/`Note`), `title`, `bookId?`, `deletedAt` |
| `.paperkite/trash-config.json` | `TrashConfig` (`src-tauri/src/storage/trash.rs`) | `[已实现]` | 本地回收站自动清理策略：`schemaVersion`, `autoPurgeDays`（`0`/`7`/`15`/`30`/`90`，默认 `30`，不参与 WebDAV 同步） |
| `<appDataDir>/logs/paperkite.log*` | `AppLogger` / `LogInfo` (`src-tauri/src/logging.rs`) | `[已实现]` | 本地运行错误日志（独立于工作区不参与同步；单文件 `1 MiB` × 最多 `4` 份硬上限 `4 MiB`，单条截断 + 10 秒重复报错自动合并） |
| `sync-manifest.json` & `.paperkite/sync-state.json` | `SyncManifest` / `LocalSyncState` (`src-tauri/src/models/sync.rs`, `src-tauri/src/sync/config.rs`) | `[已实现]` | `schemaVersion`, `rev`, `updatedAt`, `files` (`path -> { sha256, updatedAt, size, deleted }`), 本地基线与退避状态 |
| `.paperkite/sync-config.json` & `.paperkite/device.json` | `SyncConfig` / `DeviceInfo` (`src-tauri/src/sync/config.rs`) | `[已实现]` | WebDAV 非敏感连接参数（`endpoint`, `remoteBasePath`, `username`, `autoSync`, 防抖/间隔）与设备 ID；密码仅存系统凭证库 |

---

## 2. 核心可扩展接口与引擎原语

| 抽象/原语 | 模块路径 | 状态 | 职责与实现 |
| :--- | :--- | :---: | :--- |
| `WorkspaceStore` & `atomic_write_*` | `src-tauri/src/storage/mod.rs` | `[已实现]` | 工作区路径校验（防穿越）、同目录临时文件 → `sync_all` → 原子重命名替换 |
| `Exporter` (`TxtExporter` / `MarkdownExporter`) | `src-tauri/src/transfer/mod.rs` | `[已实现]` | 按单章/分卷/整书导出 TXT / Markdown（支持缩进与空行格式控制），预留 DOCX / EPUB |
| `Importer` (`TextImporter`) | `src-tauri/src/transfer/mod.rs` | `[已实现]` | 文本导入与默认/自定义正则分章预览及批量导入 |
| `SyncProvider` (`WebDavProvider`) & `CredentialStore` | `src-tauri/src/sync/{mod,webdav,credentials,engine,conflict}.rs`, `src-tauri/plugins/paperkite-keystore/` | `[已实现]` | WebDAV 增量清单同步、目录缓存防限流、429 指数退避、桌面 `keyring` 与 Android Keystore（AES-256-GCM 原生插件）安全凭证存储、三路合并/冲突管理 |
| `EntityMatcher` & `EditorExtensionRegistry` | `src/editor/entityMatcher.ts`, `src/editor/extensions.ts` | `[已实现]` | Aho-Corasick 最长词优先匹配、CodeMirror 6 视口装饰层与 IME 保护、插件注册口 |

---

## 3. Tauri IPC Commands 清单

> 前端统一经由 `src/api/tauri.ts` 强类型调用；Rust 后端全部注册在 `src-tauri/src/lib.rs`，错误统一序列化为 `{ code, message }`。

### 已实现命令（66 个）

| 分组 | 命令名 | 职责与主要返回 |
| :--- | :--- | :--- |
| **System & Logging** | `get_app_info`, `open_workspace_folder`, `save_export_file`, `check_app_update`, `download_and_install_update`, `open_external_url`, `write_client_log`, `get_log_info`, `clear_logs`, `open_logs_folder` | 返回 `AppInfo`（版本、平台、`schemaVersion`、后端就绪态、`workspacePath`）、桌面端打开本地工作区目录（移动端返回友好提示）、导出文本原子写入 `exports/` 目录、手动连接 GitHub Releases 检查更新与 Windows 官方源流式覆盖更新、桌面端安全打开 HTTPS 外部链接，以及前端日志上报、本地轮转日志占用查询、清空与桌面打开日志目录 |
| **Workspace & Profile** | `get_workspace`, `create_book`, `update_book`, `delete_book`, `reorder_books`, `set_book_cover`, `read_asset_data_url`, `get_author_profile`, `save_author_profile`, `get_workspace_stats` | 工作区初始化、多书管理与手动排序（`update_book` 同步支持 `entityTagOrder` / `noteTagOrder` 与 `extensions` 更新）、可选书籍封面/本地作者头像资料读写（含 WebDAV 同步支持）及跨全书码字数据汇总 |
| **Catalog & Chapter** | `get_book_tree`, `create_volume`, `update_volume`, `delete_volume`, `create_chapter`, `update_chapter_meta`, `reorder_catalog`, `delete_chapter`, `read_chapter`, `save_chapter`, `get_daily_stats` | 分卷/无卷章节增删改排序、正文原子读写（支持 `activeSecondsDelta` 活跃时长记录）、自动条件快照与每日字数流水 |
| **Outline** | `create_book_outline`, `update_book_outline`, `delete_book_outline`, `read_outline`, `save_outline` | 多总纲 CRUD 及总纲 / 卷纲 / 章纲正文读写（`OutlineDocument`） |
| **Entity** | `list_entities`, `save_entity`, `delete_entity`, `find_entity_appearances` | 图标+标签分组设定卡 CRUD 及基于 `aho-corasick` 的全书出场章节统计 |
| **Note** | `list_notes`, `save_note`, `delete_note` | 本书独立笔记管理（支持置顶与标签分组；前端已移除全局笔记入口） |
| **Snapshot** | `list_snapshots`, `read_snapshot`, `create_manual_snapshot`, `restore_snapshot` | 自动/手动历史快照查看、恢复前兜底留档与一键恢复 |
| **Trash** | `list_trash`, `restore_trash_item`, `purge_trash_item`, `empty_trash`, `get_trash_config`, `set_trash_config` | 软删除回收站查看（自动清理超期项）、一键还原、单项清理、清空与本地自动清理保留时长配置 |
| **Search & Transfer** | `search_workspace`, `search_book`, `replace_in_book`, `preview_import_txt`, `execute_import_txt`, `export_book` | 跨全书库全局检索、书内全量多命中行查找（含 `subtitle` 与 `occurrences[]`）与按勾选文档（`targetIds`）批量替换（替换正文前自动快照）、正则分章导入、TXT/Markdown 导出 |
| **Sync & Conflict** | `get_sync_config`, `save_sync_config`, `test_sync_connection`, `trigger_sync`, `get_sync_status`, `list_conflicts`, `resolve_conflict` | WebDAV 系统凭证配置、连接测试、后台增量清单同步、状态查询、冲突列表与左右 Diff 解决 |

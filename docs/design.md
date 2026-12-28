# 纸鸢 (Paperkite) 需求与架构设计总纲

本文档为「纸鸢 (Paperkite)」的现行架构与设计总纲，聚焦产品边界、分层架构、存储布局、关键引擎协议与双端不变量。字段 Schema 与 IPC 契约见 [interfaces.md](interfaces.md)，协作与发版规范见 [AGENTS.md](../AGENTS.md)。

---

## 1. 产品定位与核心边界

| 维度 | 设计决策 |
| :--- | :--- |
| **产品形态** | 面向长篇小说创作的离线优先工作台（书卷章目录、三级大纲、标签分组设定集、独立笔记、字数统计、历史快照与回收站） |
| **目标平台** | Windows + Android 双端功能对等，按 `< 768px` 断点拆分为独立视图树并共享 Pinia Store |
| **分发边界** | 零中心化账号与自建服务，采用自带存储（BYOS）；代码、用户数据与敏感凭证严格隔离 |
| **正文模型** | 极致纯文本（无侵入格式标记）+ 视口动态词库高亮装饰层；大纲/设定/笔记支持结构化字段与 Markdown |
| **数据边界** | 设定、大纲、笔记均严格收敛在单书维度，不做全局笔记与书籍分组；本地明文 `.txt` + JSON 可脱离软件抢救 |
| **存储与扩展** | 所有写入走原子替换；持久化 JSON 统一带 `schemaVersion` 与 `extensions`；同步、导入导出与编辑器扩展均面向接口设计 |
| **同步与安全** | 内置全自动增量 WebDAV 同步（防限流退避）；自动快照 + 软删除回收站 + 冲突永不静默覆盖；凭证与运行日志严禁入库或上云 |
| **视觉与体验** | 极简纯白 / 护眼暖纸 / 深灰暗黑三套平等主题，支持离线霞鹜文楷、纯视觉首行缩进与三档段落空行 |

---

## 2. 四层技术架构

```mermaid
flowchart TD
    subgraph UI["第 1 层：前端界面层 (Vue 3 + TypeScript + Pinia)"]
        A1["桌面多栏多标签工作台 / 移动端三级页面栈与双抽屉"]
        A2["三级大纲 / 设定集 / 笔记 / 查找替换 / 冲突 Diff / 站内统一浮层"]
    end

    subgraph Editor["第 2 层：独立写作引擎 (CodeMirror 6 纯 TS)"]
        B1["中文纯文本排版 (纯视觉缩进 / 三档段落空行 / 批量排版 / 覆盖层占位 / IME 保护)"]
        B2["Aho-Corasick 词库匹配 + 视口局部高亮与隐私焦点装饰层"]
    end

    subgraph Bridge["第 3 层：Tauri v2 跨端外壳与原生插件"]
        C1["Windows WebView2 (无边框窗口) / Android System WebView"]
        C2["类型安全 IPC + Android Keystore / Nav / IME / Transfer (SAF) 独立插件"]
    end

    subgraph Core["第 4 层：Rust 本地核心后端 (src-tauri)"]
        D1["WorkspaceStore & 原子存盘 / 自动快照 / 回收站 / 滚转运行日志"]
        D2["全文检索替换 / Importer & Exporter / 应用更新器"]
        D3["SyncProvider (WebDAV 清单增量同步 / 三路合并 / 退避重试)"]
    end

    UI <--> Editor
    UI <--> Bridge
    Bridge <--> Core
    Core <--> FS["本地工作区目录 (纯文本 + JSON)"]
    Core <--> Cloud["外部 WebDAV 云端 (坚果云 / NAS / Nextcloud)"]
```

---

## 3. 本地存储布局与防丢稿机制

### 3.1 目录结构

```text
<AppDataRoot>/
├── logs/                               # 独立滚转运行日志（不参与同步）
│   └── paperkite.log*
├── exports-staging/                    # 双端导出临时暂存目录（流式写完即清理）
└── workspace/
    ├── workspace.json                  # 全局书籍索引与排序
    ├── profile.json                    # 本地作者名片
    ├── assets/avatar.*                 # 作者头像（纳入同步）
    ├── books/<bookId>/
    │   ├── book.json                   # 书目元数据、卷章目录树、多总纲索引、标签排序与单书编号覆盖
    │   ├── cover.*                     # 书籍封面（可选，纳入同步）
    │   ├── outlines/                   # book_<id>.md / vol_<id>.md / chap_<id>.md
    │   ├── chapters/
    │   │   ├── <chapterId>.txt         # 极致纯文本正文（UTF-8, LF）
    │   │   └── <chapterId>.conflict.<tag>.<ts>.txt  # 同步冲突副本
    │   ├── entities/<entityId>.json    # 图标 + 色标 + 标签分组设定卡
    │   ├── notes/<noteId>.json         # 本书独立笔记
    │   └── stats/daily-stats.json      # 每日字数与活跃时长流水
    ├── trash/<trashId>/                # 软删除回收站（不参与同步，按保留天数自动清理）
    └── .paperkite/                     # 仅本机运行态（不参与同步）
        ├── device.json                 # 本机唯一设备标识
        ├── sync-config.json            # WebDAV 非敏感连接参数
        ├── sync-state.json             # 上次同步基线 manifest 与退避状态
        ├── sync-bases/                 # 上次同步的本地三方基线（支撑 workspace.json 与 book.json 真三路合并）
        │   ├── workspace.json
        │   └── <bookId>.json
        ├── trash-config.json           # 回收站自动清理时长配置
        ├── export-prefs.json           # 桌面端上次导出目录偏好
        └── snapshots/<bookId>/         # 本地全文档历史快照（手动 / 自动双配额隔离）
            ├── <chapterId>/{index.json, <snapId>.json.gz}
            ├── outlines/<scopeKey>/{index.json, <snapId>.json.gz}
            └── notes/<noteId>/{index.json, <snapId>.json.gz}
```

### 3.2 防丢稿与运行日志不变量
- **前端统一保存闭环、操作锁定与编辑器隔离**：章节正文、内嵌章纲与大纲/笔记/设定五类编辑器全部接入 single-flight + 代次保护 + `isSuspended` 挂起态自动保存控制器（`useAutoSaveController`）与 Store 级全局 Flush 注册表；全书批量排版、书内批量替换、批量删除/清空及 Windows 关窗退出同步统一复用全屏轻量操作锁定遮罩（`OperationLockOverlay`，退出同步附「跳过同步直接退出」按钮），从交互源头禁止执行期编辑与切页；`SnapshotModal`/`TrashModal`/`TransferDialog`/`SyncSettingsModal`/`ConflictMergeModal` 均落实执行期禁关（拦截遮罩、关闭按钮、`Escape` 与 Android 返回键），冲突合并弹窗打开期自动暂停后台同步排程；Android 切后台无条件优先本地落盘再按配置触发同步；CodeMirror 6 通过 `docKey` 切换原地重建 `EditorState` 彻底隔离跨文档 Undo 历史，外部同步/恢复不污染撤销栈且 IME 组合期零破坏重建。
- **后端并发事务与启动降级自救**：全后端写路径与回收站彻底清理（含单删、清空、过期清理）严格遵守 `book_lock -> workspace_lock -> snapshot_lock` 单向无环锁层级（`book_locks` 采用 `Weak` 自动回收已释放键）；`atomic_write_bytes` 与导出落盘在 Windows 下具备杀软瞬时占用短重试（不先删旧再重命名）、Unix 下追加父目录 `sync_all`；启动后在后台线程按 1 小时 TTL 清扫工作区孤儿 `.*.tmp` 与 `exports-staging`；回收站移入/还原、删卷及换封面/头像采用两阶段事务（先落盘备份/新资源、提交索引，最后清理旧源），删章、删卷连删章与恢复章节同步更新 `daily-stats.json` 的总字数与净增差值，且损坏或缺失 `meta.json` 时保护全部含载荷目录（章/大纲/设定/笔记/书）；`read_chapter` 对缺失 `.txt` 显式报错阻断假清空覆写；启动初始化失败进入安全保护降级态（`StartupHealth`），提供打开目录与备份损坏索引后从 `books/*/book.json` 重建的自救入口（高版本 `schemaVersion` 拒绝降级覆盖）。
- **全文档双配额快照**：覆盖章节、三级大纲与本书笔记；满足定时/定量阈值或在同步覆写、冲突解决、批量替换、批量排版、快照恢复等破坏性操作前自动留档；手动留档与自动/系统备份独立配额滚动淘汰，互不挤占；彻底清理回收站或删除总纲/分卷时联动清除孤儿快照及同步基线。
- **软删除回收站**：删除书籍、章节、设定、笔记均先进入回收站，按用户可配保留天数在启动与打开时自动清理。
- **防膨胀脱敏运行日志**：独立于工作区并排除同步，自动捕获 Rust Panic（非阻塞 `try_lock` 防自死锁）、IPC 失败与前端未捕获异常，具备 32 键滑动去重窗、轮转失败降级截断死守 `4 MiB` 硬上限，以及 ANSI/控制字符/认证头/URL userinfo/密钥键值/OS 用户名路径脱敏。
- **应用层与更新/资源安全边界**：Tauri 启用精确生产 CSP 与 `devCsp`（外链同步脚本 `public/theme-init.js` 严格遵守 `script-src 'self'` 消除深色模式冷启动闪白），按端拆分 `capabilities/default.json` 与 `capabilities/desktop.json`，Windows NSIS 安装脚本无条件检测既有安装路径并锁定 `/D=` 防双目录覆写；Markdown 渲染采用 `DOMPurify` 最小标签白名单（禁 `<img>`/表单/脚本/`style`/`iframe`/`svg`），设定预览与更新日志仅放行 `https://` 链接并统一拦截经 `open_external_url` 交由系统浏览器打开（移除 `http://` 与 `window.open` 兜底）；应用内更新按 SemVer 2.0.0 严格比对预发布号并忽略 `+build` 元数据，锁定本仓库发布路径与逐跳 HTTPS 官方域重定向、下载至 `<appDataDir>/updates/upd_<ulid>` 并强制校验发版流水线生成的 `SHA256SUMS.txt`（缺清单或失配一律拒绝自动安装）；快照解压（`32 MiB`）、封面/头像读写与打包（精确文件名白名单 + `2 MiB`）、WebDAV 响应（清单 `16 MiB` / 文件 `64 MiB`）、ZIP Base64/解压/JSON（`180`/`128`/`32 MiB`）与 TXT 分章（`50 MiB` / `5,000` 章 / 正则 `2 MiB` 限额 / 禁零宽匹配）全链路强制资源上限与导入失败硬回滚；发版流水线实现 Android 编译与签名物理隔离（构建零注入 `ANDROID_KEY*`、脚本剥离非必需 env）、打包前自动执行 4 个 Android 插件纯 JVM JUnit 单测、Windows 侧执行 Rust workspace 全量单测与 clippy，并全量锁定 GitHub Actions 40 位 commit SHA 与 Rust/NDK/Build-Tools 版本。

---

## 4. 关键引擎协议

### 4.1 编辑器与对比引擎（CodeMirror 6）
- **词库高亮**：收集当前书启用高亮的设定名与别名，按最长词与最左优先编译匹配，仅扫描视口及缓冲区域并覆盖章节正文与大纲；IME 组合态期间暂停刷新，纯净或隐私模式下自动卸载。
- **正文隐私模式**：提供淡色隐身与景深模糊独立开关及多档焦点范围（选区并入清晰区、IME 保活）；开启后同步保护正文画布、内嵌章纲与标题，并屏蔽词库高亮与设定浮层；隐私与纯净模式持久化，专注模式仅会话生效。
- **纯文本排版与覆盖层占位**：章节、大纲（含内嵌章纲）与笔记分别独立配置纯视觉首行缩进与三档段落空行，正文文件不写入全角空格，导出与复制按选项动态补齐；单篇一键排版可撤销，目录级批量排版前自动留存系统快照；占位提示采用 `.cm-scroller` 独立视觉覆盖层，规避 Android WebView 内联 widget 引起的双光标分裂。
- **差异对比**：快照与冲突 Diff 采用分层行级对比，超预算区间自动降级并展示统一警示横幅，确保超大文本下不卡死且用户知情。

### 4.2 全自动增量 WebDAV 同步协议

```mermaid
sequenceDiagram
    participant App as 本地 Paperkite (Rust Sync)
    participant LocalState as 本地基线 sync-state.json
    participant Cloud as WebDAV 云端 (坚果云/NAS)

    Note over App: 触发：启动 / 停笔防抖(可关) / 切章切书(有改动) / 离开兜底 / 手动
    App->>Cloud: 1. GET sync-manifest.json (单次请求比对差异)
    Cloud-->>App: 返回远端 Manifest
    App->>LocalState: 2. Local vs Base vs Remote 三路比对

    alt 仅远端有更新
        App->>Cloud: 仅 GET 变更文件并原子写入本地
    else 仅本地有更新
        App->>Cloud: 仅 PUT 变更文件并更新 sync-manifest.json
    else 双端离线修改同一文件
        App->>Cloud: GET 远端版本
        App->>App: 结构化 JSON 执行字段级合并；正文保留较新版并将另一端落盘 .conflict.* 待 Diff 合并
    end

    App->>LocalState: 3. 更新本地同步基线
```

- **拉取前预览确认与两阶段暂存**：同步配置默认开启 `confirmBeforePull`（可随时在设置中关闭）：仅本地上传时静默完成；检测到需写入/修改/删除/合并/冲突本地的远端变更时，阶段 1（`prepare_sync_plan`）仅在后端 `SyncManager` 内存中暂存 `PendingSyncPlan`（超过 `48 MiB` 或 `500` 文件自动退化为轻量清单模式，仅预拉核心索引解析可读标题，点击单条详情按需单文件拉取并校验 SHA-256），确认前零触碰本地工作区与基线；手动同步与启动拉取直接拉起 `SyncPreviewModal`（紧凑 `+N/-M` 列表 ↔ 嵌套返回栈详情 Diff 子视图，返回先退列表再退窗口），写作中途后台自动同步不突然弹窗打断输入而是挂起计划并在双端状态入口高亮 `pending_pull` 提醒，退出/切后台兜底传 `skipPullIfPending` 跳过拉取不阻断离开；弹窗提供三出口：**确认应用**（全屏锁定 + 复核远端 ETag/rev/条目哈希，若过期返 `SYNC_PLAN_STALE` 自动刷新预览，一致则复用已缓存字节走既有锁内 SHA-256 TOCTOU 复核与 `pre-sync` 快照原子落盘）、**另存云端变更 (`.zip`)**（流式打包可读中文结构与 `变更摘要.txt` 走双端原生保存，零改本地与云端，保存成功后自动关闭 `autoSync` 切为仅手动同步）与**取消**（二次确认后丢弃暂存计划并关闭 `autoSync` 切为仅手动同步）。
- **防限流、并发安全、三路合并与协议边界**：支持自动/仅手动模式、防抖与最小同步间隔限流及 `429`/`503` 有上限（`<= 3600s`）指数退避；`remoteBasePath` 强制必填非空（禁止落盘到 WebDAV 根目录）；`sync-manifest.json` 拉取经 `read_json_bytes` 拦截高版本 `schemaVersion`，写入附加 `If-Match` / `If-None-Match: *` 乐观并发锁（遇 `412` 自动重试合并并在循环外累加落盘计数，仅提交成功后落盘本地基线）；新对象采用向后兼容的内容寻址不可变路径 `blobs/<sha256>`（清单登记可选 `remoteKey`，缺失时回退逻辑 `rel_path` 兼容存量云端书库），同步末尾**不再**自动 `DELETE` `blobs/*`，彻底消除跨端 GC 误删活跃对象竞态，冗余历史对象统一交由同步设置「同步维护与数据清理」区的「清理历史对象」低频手动入口（先拉取非空远端清单，仅在默认 24 小时安全宽限期后清理未被引用且时间戳可确认的合法 `blobs/<64hex>`，并顺带走 `If-Match` CAS 清理过期 `deleted: true` 删除墓碑且保底不清空全表）；`get_sync_status` 改用轻量 `count_conflicts` 避免状态轮询全量读冲突正文；同区提供手动「清空云端全部同步数据」入口（直接整目录 `DELETE <remoteBasePath>/`，成功后自动联动重置本机基线并关闭同步开关，保留全部本地作品）；切换同步目标（`endpoint`/`remoteBasePath`/`username`）自动重置本地基线与 `sync-bases/`，未切换目标但远端清单缺失或为空且本地基线非空时中止同步防清空本地书库（提供手动「重置同步基线」恢复入口）；全路径下载强校验实测 SHA-256 与远端清单一致，变更子文件前前置预检核心索引 JSON（`workspace.json`/`profile.json`/`book.json`/`daily-stats.json`），并覆盖 `entities/*.json`/`notes/*.json` 的结构与 ID/bookId 校验（含 Case 3D）；网络下载/合并落盘及 Case 0 基线刷新均在写锁内复核磁盘 SHA-256 防 TOCTOU 覆盖实时输入与基线污染；头像/封面按 LWW 收敛，冲突文件名采用毫秒精度并兼容旧秒级格式解析，`resolve_conflict` 校验父书与 JSON ID 一致性并支持对孤立/损坏冲突直接 `discard_conflict` 丢弃；`hasConflict` 角标由本地目录扫描实时派生；凭证自动迁移仅限同源且 `username` 一致并在写配置成功后清理旧键；全部同步写/网络/冲突管理命令统一经 `async + spawn_blocking` 执行防阻塞 UI/安卓主线程；公网 WebDAV 强制 HTTPS 并禁止降级或跨源重定向。

---

## 5. 双端界面与架构边界

### 5.1 全局不变量
- **禁用原生浏览器弹窗与 `<select>`，统一弹窗无障碍外壳**：全站确认框、右键/三点菜单、下拉选择、滑条、导入导出弹窗及桌面端悬停提示均使用站内统一组件（移动端跳过 Tooltip）；全部独立与内联弹窗统一接入行为型外壳 `AppModalShell`（全局模态栈顶层裁决 `Escape` 与 `Tab` 焦点环、执行期禁关与关闭焦点回弹，由 `modalA11yGuard` 静态守卫防遗漏），`AppSelect` 与 `AppContextMenu` 支持方向键/Home/End/Enter 完整键盘导航。
- **样式单一数据源与编辑契约**：跨视图复用的主题色标与全局状态样式（如 `.pk-entity-tone`、`.pk-ime-hide-bar`、`.pk-switch`）统一收口至 `tokens.css` / `base.css`，不在业务组件内重复定义，也不使用未定义 CSS 变量的硬编码色值回退；全站文案直白脱敏，全新安装默认空白书架与「作者」名片，正文与非正文文档统一无感自动保存。
- **导入导出职责边界**：大厅书架管整书（文本正则分章建书与 `.zip` 无损便携书包）；书内四页双端对称管本模块及单项/分卷/批量导入导出（可读结构化头 + 纯文本兜底 + 冲突策略）；保存路径由 Windows 系统文件框与 Android SAF 原生插件承接。

### 5.2 双端视图与 Android 原生边界
- **桌面端（`>= 768px`）**：无边框多书籍多文档同级标签工作台，左右辅助栏与四类列表协同；支持鼠标拖拽与批量/排序模式。
- **移动端（`< 768px`）**：三级页面流转（大厅 → 独立书籍信息页 → 全屏写作/详情页），由页面栈统一管理前进与返回；全写作页共享左抽屉、防误触快捷标点栏与可调高底部工具抽屉，软键盘展开时自动隐藏底部导航栏防止顶起。
- **四个独立 Android 原生插件（严禁跨职责耦合）**：
  - `paperkite-keystore`：WebDAV 凭证系统安全存储（`vaultLock` 事务串行化、`fd.sync()` 原子落盘、`v2:` 封包强制 12 字节 IV + 16 字节最小 GCM tag + 绑定 `accountStorageKey` 的 GCM AAD，读取旧 `v1` 凭证自动无损重加密升级，损坏先备份报错不静默清库、仅永久失效异常删单条）；
  - `paperkite-android-nav`：按前端 `hasActiveBackLayer` 通过 `window.__paperkiteAndroidNav.setBackInterceptEnabled` 动态启停 `OnBackPressedCallback`（含生命周期与防重入校验），无活跃返回层时完整释放 Android 13–15 Predictive Back，有活跃层时按「浮层/模式/自定义标点 → 抽屉/子页 → 页面栈」逐级拦截；
  - `paperkite-android-ime`：Android 11+ 基于 `WindowInsetsCompat.Type.ime()` 精准避让软键盘，经 `WindowInsetsControllerCompat` 同步三主题状态栏/导航栏图标明暗（API 30–34 启用透明系统栏与短边挖孔模式），监听 `displayCutout` 下发 `--pk-safe-left`/`--pk-safe-right` 避让横屏挖孔（Android 7–10 保持 `ADJUST_RESIZE`）；
  - `paperkite-android-transfer`：基于系统 SAF（`ACTION_CREATE_DOCUMENT` / `ACTION_OPEN_DOCUMENT`）在单线程后台线程池执行 64 KiB 流式读写导出与导入选文件暂存，持久化 pending 路径至私有 `SharedPreferences`，强制校验源文件/目标目录 `canonicalFile` 位于受控 `exports-staging` 目录、清洗建议文件名并在异常时清理半成品文档。

---

## 6. 预留扩展点（v2+）

| 扩展能力 | 预留底层接口与数据口子 |
| :--- | :--- |
| **无污染正文批注** | 外挂 `annotations/<chapterId>.json` + CodeMirror 6 `EditorExtensionRegistry`，正文 `.txt` 零改动 |
| **码字热力图与趋势图** | 直接消费已持续采集的 `stats/daily-stats.json` |
| **DOCX / EPUB 导出** | 实现后端 `Exporter` trait 并注册格式项 |
| **多同步通道（S3 / R2 / Git）** | 实现后端 `SyncProvider` trait，复用三路清单同步与 Diff 合并引擎 |
| **正文可选轻量 Markdown** | 章节元数据已保留 `format: "plain"` 字段，可按章平滑扩展 |
| **关系图谱 / 时间线** | 设定卡与索引已统一预留 `extensions` 字段 |

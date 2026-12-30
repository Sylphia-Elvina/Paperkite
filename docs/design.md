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
| **视觉与体验** | 极简纯白 / 护眼暖纸 / 深灰暗黑三套平等主题，支持离线霞鹜文楷、本机自定义字体（仅存本机不上云）、纯视觉首行缩进与三档段落空行 |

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
├── fonts/                              # 本机自定义字体（meta.json + custom-font-<ulid>.{ttf,otf,woff2}，仅存本机不参与同步）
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
        └── snapshots/                  # 本地全文档历史快照（手动 / 系统保护 / 自动三桶配额隔离）
            ├── config.json             # 自动快照备份间隔配置（仅本机）
            └── <bookId>/
                ├── <chapterId>/{index.json, <snapId>.json.gz}
                ├── outlines/<scopeKey>/{index.json, <snapId>.json.gz}
                ├── notes/<noteId>/{index.json, <snapId>.json.gz}
                └── entities/<entityId>/{index.json, <snapId>.json.gz}
```

### 3.2 防丢稿、并发与安全不变量
- **前端统一保存、操作锁定与撤销隔离**：四类可写编辑器（章节、大纲、笔记、设定卡）全部接入支持动态防抖延迟（`1/2/3/5s` 本机配置）+ single-flight + 代次/挂起保护的统一自动保存控制器与全局 Flush 注册表（双端章节页顶部内嵌章纲卡仅作只读预览，全站大纲保存唯一收口至 `OutlineTabEditor`）；同步重载、刷新广播与自动/手动/离场同步前强制刷写长章输入缓冲与待保存草稿（失败中止同步），移动端切后台（`visibilitychange`/`pagehide`）刷盘失败时阻断后台同步；高危写盘或网络流程（批量排版/替换/删除、手动同步、应用云端同步计划含 stale 刷新、导入、快照恢复、云端清理/重置、Windows 自动更新）统一走全屏轻量操作锁定遮罩与弹窗执行期禁关（写盘操作锁活跃期间桌面端关窗直接拦截防强杀，仅常规退出同步保留超时跳过），且批量改写中途报错时通过 `finally` 同步已落盘项的内存草稿与目录树；跨文档复用编辑器通过重建状态彻底隔离 Undo 历史且保护 IME 组合期，未就绪/读盘报错/目标不存在时统一展示 `AppStateNotice` 禁止盲输。
- **后端无环锁序、两阶段事务与启动自救**：全后端写路径严格遵守 `book -> workspace -> snapshot` 单向无环锁序，网络 I/O 零持锁；原子存盘与导出落盘均走临时文件 + `sync_all` + 原子替换（Windows 杀软占用短重试、Unix 父目录 `sync_all`），启动后台定时清扫过期孤儿暂存文件；删改、移入回收站与替换资源坚持两阶段先写后删，缺正文显式报错防假清空覆写；启动初始化异常转入降级保护态，后端所有业务命令由 `StartupHealth::ensure_healthy()` 硬拦截且前端采用 fail-closed 进入恢复页，支持备份损坏索引后从各书 `book.json` 重建（高版本 `schemaVersion` 拒绝降级覆盖）。
- **全文档三桶配额快照与回收站**：快照覆盖章节、三级大纲、本书笔记与设定卡（设定卡存规范化业务载荷、弹窗转中文可读排版与 Diff，恢复保留原 ID 与排序）；手动（20）/ 系统保护（20）/ 日常自动（30）三桶独立配额隔离且先原子提交 `index.json` 后删淘汰旧文件；日常自动快照纯按本机配置的分钟间隔触发（可关闭），清空或单次字数骤减 ≥ 200 字覆写前强制对磁盘旧稿建 `before_drop` 保护快照，恢复/替换/覆盖导入/冲突裁决前保护快照失败即中止覆写；删除作品/章节/设定/笔记均先软删除至回收站并联动更新每日字数统计，彻底清理时同步回收对应快照（含设定卡）与本地同步基线。
- **脱敏滚转日志与外部安全边界**：运行日志独立存放在工作区外，具备硬体积上限、滑动去重与敏感信息脱敏；前端启用严格 CSP（配合外链启动脚本消除深色闪白）、Markdown 严格标签白名单（禁 `<img>` 与脚本）及 `https://` 外链统一交由系统浏览器打开；应用内更新锁定官方仓库与逐跳 HTTPS 重定向，强制校验发版产物 `SHA256SUMS.txt`；导入、解压、图片读写与远端响应全链路施加体积/数量硬上限与失败原子回滚；发版流水线物理隔离 Android 编译与签名并锁定工具链版本。

---

## 4. 关键引擎协议

### 4.1 编辑器与对比引擎（CodeMirror 6）
- **词库高亮**：收集当前书启用高亮的设定名与别名，按最长词与最左优先编译匹配，仅扫描视口及缓冲区域并覆盖章节正文与大纲；IME 组合态暂停刷新，纯净或隐私模式下自动卸载。
- **正文隐私模式**：提供淡色隐身与景深模糊独立开关及多档焦点范围（选区并入清晰区、IME 保活）；开启后同步保护正文画布、内嵌章纲与标题并屏蔽词库高亮与设定浮层；隐私与纯净模式持久化，专注模式仅会话生效。
- **纯文本排版与覆盖层占位**：章节、大纲与笔记分别独立配置纯视觉首行缩进与三档段落空行，正文文件不写入全角空格，导出与复制按选项动态补齐；占位提示采用独立视觉覆盖层，规避 Android WebView 内联节点引起的双光标分裂。
- **差异对比**：快照、同步预览与冲突 Diff 采用分层行级对比（Patience 锚点 + 预算化 Myers），超预算区间自动降级并展示统一警示横幅。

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
        App->>App: 结构化 JSON 字段级合并；正文/设定/笔记/大纲严格冻结本地，云端落盘 .conflict.remote.* 并暂停同步待二选一
    end

    App->>LocalState: 3. 更新本地同步基线
```

- **两阶段拉取预览与确认交互**：默认开启 `confirmBeforePull`，仅本地上传时静默完成；存在需写入/修改/删除/合并/冲突本地的远端变更时，先在后端内存暂存计划并一并记录本地同步文件哈希摘要（超限自动退化轻量清单按需单文件拉取），确认前零触碰本地数据；确认提交时若远端清单或本地任意同步文件发生变动均返回 `SYNC_PLAN_STALE` 自动刷新预览。手动/启动拉取弹出预览确认窗，写作中途后台同步仅挂起 `pending_pull` 提醒不打断输入，离开兜底跳过拉取。预览列表按固定顺序分分类选项卡（`全部 / 章节 / 设定 / 大纲 / 笔记 / 其他`，0 项隐藏，`merge` 在 UI 统一归入 `修改`，二进制图片双端变更归入 `修改`），详情页与冲突窗共享公共单栏折叠 Diff 原语（`UnifiedLineDiffViewer`）及设定卡/笔记/作者资料中文可读排版，支持「仅看变动行」与「查看全文」双模式、确认应用、另存可读 `.zip` 或取消并切回手动同步（`plan_id` 不匹配时绝不误关 `auto_sync`）。
- **严格冲突冻结、全库同步暂停、源头禁删与完整二选一**：
  - 同步路径在边界 `path_filter.rs` 一次性解析为强类型 `SyncPathTarget` / `SyncTextDocTarget`（含 `OutlineScope`）并全程穷尽 `match` 分派；`profile.json` 在冲突列表归入 `kind: "other"` 并按路径映射为作者资料可读排版。
  - 文本/JSON 文档发生三路冲突（含首次无基线同名异内容）时，**本地主文件一字不动**，云端版本仅下载落盘为防碰撞 `.conflict.remote.<ts>.*` 副本，云端 `sync-manifest.json` 保持云端原条目不变，同时在 `.paperkite/sync-state.json` 的 `pending_conflicts` 中持久化对应云端 `SyncFileEntry`（本机 `base_manifest` 对该文件维持旧基线）。
  - 只要工作区存在未解决冲突，前后端统一**暂停全库自动同步与手动同步**（`conflict` 状态优先级高于 `pending_pull`；后端 `trigger_sync`/`prepare_sync_plan`/`commit_sync_plan` 返回 `SYNC_CONFLICTS_PENDING` 硬拦截；6 处业务删除入口——删书/删卷/删章/删总纲/删设定/删笔记——命中关联冲突同样返回 `SYNC_CONFLICTS_PENDING` 源头禁删；日常状态刷新仅消费 `status.conflictCount`，打开冲突窗时再按需调用 `list_conflicts` 拉取全文；所有冲突窗入口统一前置 `flushPendingSaves()`，失败阻断打开）。
  - 冲突弹窗统一采用**「本地 / 云端」（本地在左）**完整二选一（`resolve_conflict(conflictId, "local" | "remote")`），支持 **D1 单栏红绿折叠 Diff** 与 **F1 全文通读（桌面双栏 / 移动分段切换）**，移除按段勾选、手改合并与常规丢弃副本；`pre-conflict-resolve` 保护快照覆盖章节/大纲/设定/笔记四类核心文档（失败中止裁决），选云端覆写全部结构化元数据（含 `workspace.json`/`book.json`/`profile.json`/`daily-stats.json`）均执行高版本 `schemaVersion` 拒降级、损坏留底与 `sync-bases` 更新，且仅在同目标最后一份冲突副本移除后才推进 `base_manifest`；逃生舱 `discard_conflict` 严格收紧为仅当双侧皆不可采用（`!canAdoptLocal && !canAdoptRemote`）时放行，仅删本地 `.conflict.*` 副本、不留暗 `.bak`、绝不推进基线。全部冲突清空关窗后，自动同步模式立即触发后台同步推上云，手动模式解除冻结并提示。
- **内容寻址、CAS 先提交后落盘与目录删除联动一致性**：
  - 支持自动/手动模式、停笔防抖、最小推送间隔与 `429`/`503` 有上限指数退避；`remoteBasePath` 必填非空，公网 WebDAV 强制 HTTPS 并禁跨源重定向。
  - 同步前先基于内存中的全量文件与索引变更预计算 `workspace.json` / `book.json` 联动保活约束（`linkage.rs`）：一端删整书/分卷/整章而另一端改动对应卷名或任意子文件（含卷纲/章纲/总纲/设定卡/笔记/重命名）时，双向保活整书、分卷与整章并补齐未改动子文件（含 `preview.rs` 预览一致化），杜绝整书空壳、有卷无卷纲与幽灵孤儿；本地损坏 JSON 禁止 Case 2 上传污染云端；Phase B 按 `(rel_path, expected_sha)` 去重预建 `pre-sync` 快照并拦截高版本 `schemaVersion`（fail-closed 且 CAS 成功前零写 `.corrupt.*.bak`），结构化合并与不可变对象（`blobs/<sha256>`）上传均留在内存，**仅在 `put_manifest` CAS 提交成功后**才在 Phase D 锁内执行损坏留底、原子落盘本地文件/冲突副本（中途 I/O 失败保底持久化已落盘 `pending_conflicts`）、`sync-bases` 与 `sync-state.json`。
  - 清单写入附带 `If-Match`/`If-None-Match` 乐观并发锁，识别弱 ETag (`W/`) 明确报错防死循环 `412`，无 ETag 网盘复检遇远端清单消失或 `rev.saturating_add(1) != target` 均中止盲写并保留复检强 ETag；下载强校验实测 SHA-256 并在写锁内复核防 TOCTOU；`webdav.rs` 仅采信 2xx/207 响应的 HTTP `Date` 头，`prune_remote_blobs` 与 `get_remote_storage_usage` 共用服务端时钟与 5 分钟未来偏差拦截（回退本机时钟时记告警并保守校验墓碑）；切换同步目标自动重置本地基线，未切换但远端清单缺失或为空且本地基线非空时中止同步防清空书库。
- **多级原生设置与维护操作**：WebDAV 设置收口在「我的 → WebDAV 云同步」原生多级设置页（总页 + 服务器与账号配置 / 同步策略设置 / 同步维护与数据清理三子页），同步或全局操作锁活跃期间禁用表单与子页跳转并锁返回，高危维护二次确认弹窗期间全程暂停后台自动同步；后端只读探活（`test_connection`、`get_remote_storage_usage`）通过 `run_lock.try_lock()` 非阻塞防并发限流；维护页提供只读 2 请求「查询云端占用」、宽限期手动「清理历史对象」（含过期墓碑 CAS 清理）、「重置同步基线」（先清排队定时器），以及保留云端同步根目录壳子的「清空云端全部同步数据」（`PROPFIND` 动态枚举子项且后删 `sync-manifest.json`，遇目录整删受限时带数量上限递归兜底防限流，成功后联动重置本机基线并关闭同步）。拉取同步删除文档后自动裁剪桌面端已删 Tab（并同步刷新存活 Tab 标题）、清空已删移动端左抽屉记忆，若当前顶页被删则清空返回栈退回书籍主页并提示。

---

## 5. 双端界面与架构边界

### 5.1 全局不变量
- **三层界面形态分界规范**：
  1. **层级 1｜导航子页面**：固定导航目的地（设置、WebDAV 云同步、回收站、关于、书内查找）双端统一为内嵌子页，彻底消除双形态；【我的】多级子页移动端采用视差左右滑动、桌面端采用轻量淡入。
  2. **层级 2｜跨上下文工作流页（`AppWorkflowShell`）**：全局/书内随时触发的多条目工具或事务审批（全库查找、导入导出、云端变更预览、历史快照、冲突合并）在桌面端为居中大浮层以保留多标签上下文，在移动端统一为 48px 顶栏 + `--pk-safe-top/bottom` 安全区 + 右进右出滑入的全屏子页（顶层挂载不销毁编辑器栈）。
  3. **层级 3｜标准弹窗（`AppDialogFrame` + `AppDialogPortal`）**：短表单、单步配置、轻量选择与二次确认在双端统一为居中轻量卡片（基于行为壳 `AppModalShell` 组合单根视觉壳 `AppDialogFrame`，外包 `AppDialogPortal` 保证 `Teleport` 与完整进出场过渡；紧凑确认框 `AppConfirmDialog` 独立保留高优先级层级 `--z-confirm`，全局报错与轻提示位于最高层 `--z-toast`）。
- **站内统一交互原语**：禁用原生浏览器弹窗与 `<select>`，全站确认框、右键/三点菜单、下拉选择、滑条、空态/加载/错误提示、设置行、导入导出、桌面悬停提示与操作锁均使用站内统一组件；全部模态弹窗统一接入行为壳 `AppModalShell`（全局模态栈、Tab 焦点环、栈顶 `Escape`/Android 返回键统一 LIFO 裁决、二级详情返回转发、执行期禁关与焦点回弹）；移动端三手势弹层（左抽屉、底部工具抽屉、设定预览 Sheet）统一接入 `dialogStack`（移动端防误弹软键盘回弹保护）与 `touchcancel` / 陈旧 fling 复位保护。
- **样式单一数据源与脱敏契约**：安全区（`--pk-safe-*`）、浮层层级（`--z-*`）、主题色标与共享样式（`tokens.css` / `base.css` / `searchShared.css` / `mobileSheetShared.css`）集中收口并受静态守卫校验，严禁引用未定义 CSS 变量及裸触屏 `:hover`；全站文案直白脱敏，正文与非正文文档统一无感自动保存。
- **导入导出职责边界**：大厅书架管整书（正则分章建书与 `.zip` 便携书包）；书内四页双端对称管本模块及单项/分卷导入导出；保存与选文件由 Windows 系统文件框与 Android SAF 原生插件承接。

### 5.2 双端视图与 Android 原生边界
- **桌面端（`>= 768px`）**：无边框多书籍多文档同级标签工作台（顶栏右上角提供全局同步与搜索/主题入口，底栏常驻状态提示），左右辅助栏与四类列表协同，支持鼠标拖拽与批量/排序模式。
- **移动端（`< 768px`）**：三级页面流转（大厅 → 独立书籍信息页 → 全屏写作/详情页），由页面栈统一管理前进与返回；章节、大纲、笔记与设定卡四类全屏主编辑页全对称挂载左抽屉，左抽屉升级为副编辑器并执行严格主副隔离（同文档「当前编辑」只读预览且零保存器，异文档可顺手修改含非当前章正文与标题并接入全局 Flush 与字数同步）；点遮罩/左滑收起左抽屉在当前主编辑页会话内保留上次查看文档记忆，系统返回键/`Escape` 保持两段式返回（详情先退回列表清空记忆，再按收起抽屉），切换或退出主编辑页自动清空记忆；写作页共享防误触快捷标点栏与可调高底部工具抽屉，软键盘展开时自动隐藏底部导航栏。
- **四个独立 Android 原生插件（严禁跨职责耦合）**：
  - `paperkite-keystore`：系统级 WebDAV 凭证安全存储（串行事务锁、原子落盘、`v2:` 封包与账号键 GCM AAD、旧 `v1` 自动无损升级与损坏备份隔离）；
  - `paperkite-android-nav`：按前端活跃返回层动态启停 `OnBackPressedCallback`，无活跃层时释放 Android 13–15 Predictive Back；
  - `paperkite-android-ime`：Android 11+ 基于 `WindowInsetsCompat` 精准避让软键盘、同步三主题系统栏明暗图标并下发横屏挖孔安全区；
  - `paperkite-android-transfer`：基于系统 SAF 在后台线程流式读写导出/导入文件，校验受控暂存目录白名单、清洗建议文件名并在异常时清理半成品。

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

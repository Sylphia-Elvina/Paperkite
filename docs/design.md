# 纸鸢 (Paperkite) 需求与架构设计总纲

本文档为「纸鸢 (Paperkite)」的现行架构与核心设计规范，聚焦产品边界、分层架构、本地存储布局、关键引擎协议与双端交互准则。具体字段 Schema 与 Tauri IPC 契约见 [interfaces.md](interfaces.md)。

---

## 1. 产品定位与核心原则

| 维度 | 设计决策 |
| :--- | :--- |
| **产品形态** | 面向长篇小说创作的离线优先工作台（书卷章目录、三级大纲、标签分组设定集、独立笔记、字数统计、历史快照与回收站） |
| **目标平台** | Windows + Android 双端功能对等，按 `< 768px` 断点拆分为独立视图树并共享 Pinia Store |
| **分发边界** | 零中心化账号与自建服务，采用自带存储（BYOS）；代码、用户数据与敏感凭证严格隔离 |
| **正文模型** | 极致纯文本（无侵入格式标记）+ 视口动态词库高亮装饰层；大纲/设定/笔记支持结构化字段与 Markdown |
| **数据边界** | 设定、大纲、笔记均严格收敛在单书维度，不做全局笔记与书籍分组 |
| **同步与安全** | 内置全自动增量 WebDAV 同步（防 429 限流）；原子存盘 + 自动快照 + 软删除回收站 + 冲突永不静默覆盖 |
| **视觉与体验** | 极简纯白 / 护眼暖纸 / 深灰暗黑三套平等主题（CSS Design Tokens），支持离线霞鹜文楷字体、纯视觉首行缩进与三档段落空行 |

### 核心工程不变量
1. **离线优先与文件可读**：本地明文 `.txt` + JSON 为主数据源，脱离软件亦可直接打开抢救；同步仅后台异步执行，不阻塞写作。
2. **原子存盘**：所有落盘均经「同目录 `.tmp` → `sync_all()` → 原子 `rename`」，防止异常退出损坏稿件。
3. **版本化与面向接口扩展**：持久化 JSON 统一带 `schemaVersion` 与 `extensions` 透传；`SyncProvider`、`Exporter`、`Importer` 与 `EditorExtensionRegistry` 均面向接口设计。
4. **凭证与日志隔离**：WebDAV 密码仅存系统凭证库（Windows Credential Manager / Android Keystore），运行日志独立存放于 `<appDataDir>/logs/`，均不进入工作区或上传云端。

---

## 2. 四层技术架构

```mermaid
flowchart TD
    subgraph UI["第 1 层：前端界面层 (Vue 3 + TypeScript + Pinia)"]
        A1["桌面多栏多标签工作台 / 移动端三级流转与双抽屉"]
        A2["三级大纲 / 设定集 / 笔记 / 查找替换 / 冲突 Diff / 全局浮层 (Dialog, ContextMenu, Tooltip)"]
    end

    subgraph Editor["第 2 层：独立写作引擎 (CodeMirror 6 纯 TS)"]
        B1["中文纯文本排版 (纯视觉缩进 / 三档段落空行 / 批量一键排版 / 自研占位层 / IME 保护)"]
        B2["Aho-Corasick 词库匹配 + 视口局部高亮装饰层"]
    end

    subgraph Bridge["第 3 层：Tauri v2 跨端外壳与原生插件"]
        C1["Windows WebView2 (无边框窗口) / Android System WebView"]
        C2["类型安全 IPC + Android Keystore / Nav / IME / Transfer (SAF) 本地插件"]
    end

    subgraph Core["第 4 层：Rust 本地核心后端 (src-tauri)"]
        D1["WorkspaceStore & 原子存盘 / 自动快照 / 回收站 / 防膨胀轮转日志"]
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
├── logs/                               # 独立运行日志（不参与同步；1 MiB × 4 硬上限 4 MiB）
│   └── paperkite.log*
├── exports-staging/                    # 双端导出临时暂存目录（写完后流式拷贝至用户自选路径并清理）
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
        ├── sync-bases/<bookId>.json    # 上次同步的 book.json 本地基线（支撑目录真三路合并）
        ├── trash-config.json           # 回收站自动清理时长配置（默认 30 天）
        ├── export-prefs.json           # 桌面端上次导出目录偏好（仅本机）
        └── snapshots/<bookId>/         # 本地全文档历史快照（手动 20 + 自动/系统 30 独立配额）
            ├── <chapterId>/{index.json, <snapId>.json.gz}
            ├── outlines/<scopeKey>/{index.json, <snapId>.json.gz}
            └── notes/<noteId>/{index.json, <snapId>.json.gz}
```

### 3.2 快照、回收站与运行日志
- **全文档增量快照**：覆盖章节、三级大纲与本书笔记；满足 5 分钟间隔且有改动、净变动 ≥ 300 字，或同步覆写/冲突解决/批量替换/快照恢复前自动留档。以 `index.json` 加速列表、`flate2` gzip 压缩正文（兼容旧 `.json`），每文档手动 20 份 + 自动/系统 30 份独立配额；清理回收站/删总纲/删分卷时联动清除孤儿快照及同步基线。
- **软删除回收站**：删除书籍/章节/设定/笔记均先入回收站，按本地保留天数（默认 30 天，支持 7/15/30/90/永不）在启动与打开时自动清理。
- **防膨胀运行日志**：自动捕获 Rust Panic、IPC 失败与前端未捕获异常，单文件 `1 MiB` × 最多 4 份滚动轮转，含超长截断与 10 秒重复抑制。

---

## 4. 关键引擎协议

### 4.1 编辑器、词库高亮与隐私模式（CodeMirror 6）
- **词库高亮**：收集当前书开启高亮的设定主名称与别名，经 Aho-Corasick 编译（最长词优先 + 最左优先），仅扫描视口及缓冲区域；同时覆盖章节正文与大纲编辑器（`OutlineTabEditor.vue`），IME 组合态期间暂停刷新，开启纯净模式或隐私模式时自动卸载。
- **正文隐私模式**：独立 CM6 扩展（`src/editor/privacyMode.ts`）搭配 CSS 变量，提供淡色隐身与景深模糊两项独立开关及四档焦点范围（选区并入清晰区、IME 保活）；开启后保护正文画布、内嵌章纲与标题，并屏蔽词库高亮与设定浮层；隐私与纯净模式持久化，专注模式仅会话生效。
- **纯文本排版与自研占位层**：章节、大纲（含章纲折叠卡片）与笔记分别独立配置「纯视觉首行缩进（CSS `text-indent: 2em`，不向文件写入全角空格）」与「段落空行（不空行 / 空一行 / 空多行）」；「空一行」模式下换行无条件执行双换行且不修改用户输入；单篇一键排版可撤销、目录级批量一键排版在改写前自动留存系统快照兜底；导出与一键复制按选项动态补全角空格；占位提示采用独立覆盖层（`src/editor/cleanPlaceholder.ts`），彻底避免 Android WebView 内联 widget 导致的双光标分裂。
- **快照与冲突 Diff 引擎**：`src/utils/diff.ts` 采用「行尾归一 + 首尾公共前后缀裁剪 + 显式栈 Patience 唯一行锚点（跳过空行）+ 带预算 Myers SES 收尾」，超预算区间回退逐行比对并通过 `DiffDegradedBanner` 在快照与冲突视图顶部显式警示。

### 4.2 全自动增量 WebDAV 同步协议

```mermaid
sequenceDiagram
    participant App as 本地 Paperkite (Rust Sync)
    participant LocalState as 本地基线 sync-state.json
    participant Cloud as WebDAV 云端 (坚果云/NAS)

    Note over App: 触发：启动 / 停笔防抖 15s(可关) / 切章切书(有改动) / 离开兜底(Win关闭前/Android切后台) / 手动
    App->>Cloud: 1. GET sync-manifest.json (单次请求比对差异)
    Cloud-->>App: 返回远端 Manifest
    App->>LocalState: 2. Local vs Base vs Remote 三路比对

    alt 仅远端有更新
        App->>Cloud: 仅 GET 变更文件并原子写入本地
    else 仅本地有更新
        App->>Cloud: 仅 PUT 变更文件并更新 sync-manifest.json
    else 双端离线修改同一文件
        App->>Cloud: GET 远端版本
        App->>App: 结构化 JSON 执行字段级合并；正文保留较新版并将另一端落盘 .conflict.* 标红待 Diff 合并
    end

    App->>LocalState: 3. 更新本地同步基线
```

- **防限流、并发安全与三路合并**：默认停笔防抖 15s、最小同步间隔 60s、手动同步 3s 冷却；支持自动/仅手动模式与 `429`/`503` 指数退避；`book.json` 借助本机 `.paperkite/sync-bases/<bookId>.json` 执行字段级真三路合并（离线删卷/删章不复活），`workspace.json` / `daily-stats.json` 执行结构化合并；后端 `WorkspaceStore` 持有单向无环并发写锁（`book_lock -> workspace_lock -> snapshot_lock`，网络 I/O 期间零持锁）。

---

## 5. 双端界面与交互不变量

### 5.1 全局硬约束
- **禁用原生浏览器浮层与 `<select>`**：全站统一使用 `AppConfirmDialog`、`AppContextMenu`、`AppSelect`、`AppRangeSlider`、`TransferDialog` 与桌面端全局 `AppTooltip`（绕开 Windows 无边框窗口原生 `title` 失灵问题，移动端跳过）。
- **视觉与编辑契约**：全站标签统一淡蓝胶囊、设定别名统一灰底微圆角矩形（命中高亮蓝底），均按行分隔编辑；设定/大纲/笔记与内嵌章纲统一 2 秒停笔无感自动保存；文案直白无冗余举例，全新安装默认空白书架、作者名「作者」。
- **导入导出职责边界**：大厅书架管整书（TXT/MD 正则分章建书 + `.zip` 无损便携书包）；书内四页双端对称管本模块及单项/分卷/批量导入导出（结构化可读键值对头 + 正文，支持外部纯文本兜底与 `KeepBoth`/`Overwrite`/`Skip` 冲突策略）；保存路径由 Windows `tauri-plugin-dialog` 与 Android 独立 SAF 插件承接。

### 5.2 桌面端（`>= 768px`）与移动端（`< 768px`）架构边界
- **桌面端**：无边框多书籍顶栏 + 大厅（四栏导航，设置三级导航）+ 书籍工作区（左功能条与联动四类列表侧栏、中统一多文档同级标签栏与正文/章纲滚动流、右可折叠三页签辅助栏）；四类列表保留鼠标直接拖拽并支持三点菜单批量/排序模式。
- **Android 移动端**：三级流转（大厅 → 独立书籍信息页不自动开首章 → 全屏写作/详情页），由 `mobileBookPageStack` 维护页面栈；全写作页共享屏内右滑左抽屉（点条目叠层进二级页，支持「在主编辑页打开」压栈）、基于统一指针手势状态机（`usePointerDragStateMachine`）的防误触快捷标点栏与统一高度可手势调高的底部工具抽屉；书籍页「新建」直接弹窗内嵌切换章节/分卷并带 FLIP 过渡动画，软键盘展开时自动隐藏底部导航栏防止顶起；四类列表长按进批量选择、菜单进抓手排序模式。
- **四个独立 Android 原生插件（严禁跨职责耦合）**：
  - `paperkite-keystore`：WebDAV 凭证安全存储；
  - `paperkite-android-nav`：系统返回键按层级逐级拦截（弹窗/浮层 → 模式退出 → 抽屉/子页 → 页面栈）；
  - `paperkite-android-ime`：Android 11+ 基于 `WindowInsetsCompat.Type.ime()` 精准避让软键盘（Android 7–10 保持 `ADJUST_RESIZE`）；
  - `paperkite-android-transfer`：基于系统 SAF（`ACTION_CREATE_DOCUMENT`）流式导出保存。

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

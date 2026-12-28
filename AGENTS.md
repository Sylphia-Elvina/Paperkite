# Paperkite (纸鸢) 项目协作规则

## 项目速览

- **定位**：面向长篇小说创作的 Windows + Android 双端工作台（双端功能对等，响应式交互适配）。
- **分发边界**：先个人自用，预留开源分发（无中心化账号，BYOS 自带存储，代码与个人配置/凭证严格分离）。
- **技术栈**：Tauri v2（跨端外壳与 IPC）+ Vue 3 / TypeScript / Pinia（前端 UI）+ CodeMirror 6（独立编辑器内核）+ Rust（本地存储、快照、检索、导入导出、WebDAV 同步）。
- **视觉基调**：极简现代纯净风（极简纯白 / 护眼暖纸 / 深灰暗黑三主题，支持自定义字体、字号、行距、段距、版心宽度、首行缩进与段间空行）。

## 核心工程原则

1. **离线优先与原子存盘**：本地文件系统为主数据源；所有写入采用「写临时文件 → `sync_all` → 原子重命名」防止断电或异常退出损坏稿件。
2. **正文纯文本无侵入**：小说正文保持极致纯文本；自动词库高亮、角色悬浮卡、未来批注等功能通过动态装饰层或外挂独立文件实现，保持正文干净导出。
3. **冲突永不静默覆盖与敏感数据隔离**：双端离线修改同一文件时，保留较新版本并落盘冲突副本，由用户通过左右 Diff 视图合并；WebDAV 凭证仅使用系统安全存储，运行日志独立存放于 `<appDataDir>/logs/`，严禁写入工作区目录或上传云端。
4. **可演进的数据与接口**：持久化 JSON 统一携带 `schemaVersion` 与 `extensions` 扩展字段；同步层（`SyncProvider`）、导出层（`Exporter`）、编辑器扩展均面向接口设计，保持插件化扩展能力。
5. **WebDAV 防限流设计**：增量同步基于云端 `sync-manifest.json` 单次请求比对差异，配合防抖节流与 429 指数退避，兼容坚果云免费版等服务。
6. **文案直白无冗余举例与严格脱敏**：所有界面文案、输入框占位符与操作说明均应优先使用清晰直接的功能描述，能把功能说清楚就不举例；确需示例数据（如自动化测试、格式预览、文档示意图）时必须彻底脱敏，仅使用中性通用占位词（如「测试作品」「角色甲」「标签一」），严禁包含任何涉及真实个人或特定创作项目的专有名词。
7. **参考成熟软件做减法，以交互约束替代复杂并发防御**：架构与交互设计优先对标成熟写作软件（如 Obsidian、Joplin、Scrivener、VS Code）的稳健常规做法，避免在边缘场景过度工程化；对全书批量排版、批量替换、批量删除、退出等待同步、快照恢复、导入导出等短时高危写盘或网络流程，优先通过轻量模态锁定/进度遮罩或执行期禁关弹窗，直接禁止中途编辑与切页，从源头消除并发竞态，而非堆叠复杂状态机去硬扛“边改盘边输入”。

## 高危模块防踩坑护栏

1. **编辑与异步状态收口**：同类编辑器的自动保存与退出/切后台刷盘必须复用统一机制并接入全局 Flush 入口，禁止在业务组件内各写一套裸 `setTimeout` 防抖；异步切换、加载与检索必须带递增序号（`seq`）守卫防止迟到响应覆写新状态；跨文档复用编辑器必须隔离撤销历史。
2. **并发锁序与两阶段事务**：后端写操作严格遵循单向无环锁序（`book -> workspace -> snapshot`），网络 I/O 期间零持锁；删除、覆盖或替换资源须坚持「先写新/留底备份 → 原子提交索引 → 最后删旧」，绝不静默吞错返空覆写原稿。
3. **外部边界默认防御**：凡涉及路径解析、URL、ZIP、正则、Markdown 渲染、HTTP 响应与原生桥接，默认要求「白名单校验（含 Windows 盘符 `:` 与路径组件检查）+ 体积/数量上限 + 失败不毁原数据」；生产 Rust 代码严禁新增 `.unwrap()` / `.expect()` / `panic!()`，前端严禁引用未定义 CSS 变量。
4. **负向单测与静态守卫**：高危改动（自动保存、同步合并、快照/回收站、导入导出、安全边界）除正常路径外，必须补至少 1 条负向用例（失败、取消、并发、畸形输入）；曾踩过的模式性缺陷优先固化为静态守卫测试（如 `src/styles/scopedCssGuard.test.ts`）。
5. **单文件膨胀控制**：单个 Vue 组件或 Rust 模块超过约 600 行时，新增复杂逻辑优先拆出独立 composable 或子模块，避免在超大文件内继续打补丁。

## Git 提交、发布与双端自动构建约定

- **Git 提交信息（`commit -m`）规范**：提交标题与简明正文尽量使用中文描述，常见开发圈固定英文词汇（如 `feat`、`fix`、`docs`、`refactor`、`release`、`CI`、`IPC` 等）可保留。
- **严禁发版时在本地构建安装包**：Windows（NSIS）与 Android（APK）双端安装包均已配置 GitHub Actions 云端流水线（`.github/workflows/release.yml`）。日常发版与“构建 X.Y.Z 版本安装包”类需求一律走云端自动构建，**不要**在本地执行 `npm run tauri build` / `tauri:build:win`（除非用户明确要求本地排查打包问题）。
- **标准发版流程**：
  1. 若用户未明确指定版本号，发版前先确认目标版本号；再执行一键同步脚本 `npm run version:bump -- <X.Y.Z|patch|minor|major>`（内部调用 `.github/scripts/bump-version.mjs`），自动同步更新五处版本号（`package.json`、`package-lock.json`、`src-tauri/Cargo.toml`、`src-tauri/Cargo.lock`、`src-tauri/tauri.conf.json`，前端回退版本由 Vite 编译期从 `package.json` 自动注入；Android `tauri.properties` 的 `versionName`/`versionCode` 依赖 `tauri.conf.json`）并自动运行一致性自检（支持 `--dry-run` 预览）。
  2. 本地仅运行快速校验：`npm run version:verify`（即 `node .github/scripts/verify-version.mjs`）、`npm run typecheck`、`CI= npm run test`（Windows PowerShell 下为 `$env:CI=''; npm run test`）、`npm run build`、`cargo test --lib --manifest-path src-tauri/Cargo.toml`、`cargo clippy --lib --manifest-path src-tauri/Cargo.toml`。
  3. 回写 `docs/changelog.md` 与 `docs/progress.md`，提交并推送 `main` 分支后，创建**附注标签（Annotated Tag）**并推送，自动触发 GitHub Actions 并行构建双端安装包并发布至 GitHub Releases。
  4. **Release 中文说明自动注入**：`.github/workflows/release.yml` 会在发布时通过 GitHub API 自动提取附注标签的注释正文作为 GitHub Release 说明（并同步展示于软件内「检查更新」弹窗）；若无正文才回退 GitHub 默认英文日志。因此发版打标签时务必使用 `git tag -a --cleanup=verbatim vX.Y.Z` 写入面向用户的简明中文更新日志（`--cleanup=verbatim` 防止 Git 剥离 Markdown `###` 标题；首行可写 `Paperkite vX.Y.Z`，流水线会自动去重首行标题；事后如需微调可通过本机已登录的 `gh release edit` 修正）。

## 文档地图

| 文件 | 定位与职责 |
| :--- | :--- |
| `docs/design.md` | 需求与架构设计总纲（项目真理源；架构调整时原地修订） |
| `docs/progress.md` | 当前版本、已完成的重大功能总览与后续计划 |
| `docs/interfaces.md` | 现行 Tauri IPC 命令、核心数据 Schema 与后端 Trait 台账 |
| `docs/changelog.md` | 近期功能演进、接口变更及废弃原因记录（较早历史归档至 `docs/archive/`） |
| `docs/issues.md` | 日常问题清单与功能灵感收集本 |

## 跨对话协作与文档维护约定

- **开工同步**：新对话承接开发任务前，先阅读 `docs/progress.md` 了解当前状态，再按涉及模块查阅 `docs/design.md` 与 `docs/interfaces.md`。
- **变更回写流程**：凡本次改动涉及任一现行文档（含 `docs/` 下各文档及 `AGENTS.md` 本身）所记载的功能架构、接口与 Schema、工程约定、开发/构建/发版流程或阶段状态，必须在同一轮变更中当场同步回写所有受影响的文档（不得留待后续补充），并在回复中列出更新的文档清单与改动摘要。
- **跨对话交接与主动提醒用户约定**：
  - **新开对话 / 拆分会话提醒**：当复杂 `/plan` 定稿准备进入编码、完成一个独立里程碑/整改阶段、或单轮改动预估波及超过约 10–15 个文件时，主动建议用户先提交阶段性成果并新开干净对话执行下一阶段。
  - **写审分离（独立体检）提醒**：凡完成高危域大改（自动保存、同步合并、导入导出、快照/回收站、安全/CSP/更新器、Android 原生插件）并通过单测后，主动提醒用户另开干净对话或派独立只读审查对刚动过的模块做一次 10 分钟竞态与边界专项体检，不由写代码的同一上下文独自背书。
  - **开工前失败模式共检提醒**：在复杂需求 `/plan` 定稿前，主动附带「异常与极端边界清单」（写盘失败、快速切页/连点、弱网限流、Android 切后台/强杀、200 万字/千章压力），请用户确认有无遗漏的真实使用场景。
  - **双端真机核验提醒**：凡改动涉及 Android 原生插件（Kotlin）、IME/手势/返回栈、SAF 导出、CSP 或 Windows 关窗/自动更新时，在交付总结中明确区分「自动化已验」与「需用户在 Windows/Android 真机实测」的 2–3 条最短验证步骤。
- **文档瘦身与历史留存**：
  - `AGENTS.md`（建议 ≤ 150 行）、`docs/progress.md`（建议 ≤ 80 行，仅保留版本状态、一句话能力索引与待办，不复述设计细节）、`docs/interfaces.md` 与 `docs/design.md`（只记产品边界、架构协议与防踩坑不变量，不抄源码像素/菜单/微交互实现细节）均只保留当前有效内容。
  - 从现行文档移除废弃接口、作废方案或旧约定时，同步在 `docs/changelog.md` 留下一条简明的变更与原因记录。
  - `docs/changelog.md` 超过约 300 行时，可将较早阶段记录归档至 `docs/archive/`并在回复中列出（归档目录日常开发无需加载）。

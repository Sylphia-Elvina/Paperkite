# Paperkite (纸鸢) 项目协作规则

## 项目速览

- **定位与边界**：面向长篇小说创作的 Windows + Android 双端工作台（双端功能对等、响应式适配）；先个人自用、预留开源分发（无中心化账号、BYOS 自带存储，代码与个人配置/凭证严格分离）。
- **技术栈**：Tauri v2（跨端外壳与 IPC）+ Vue 3 / TypeScript / Pinia + CodeMirror 6 + Rust。
- **视觉基调**：极简现代纯净风（极简纯白 / 护眼暖纸 / 深灰暗黑三主题，自定义字体与纯视觉排版）。

## 核心工程原则

1. **离线优先与原子存盘**：本地文件系统为主数据源；所有写入遵循「临时文件 → `sync_all` → 原子重命名」，防断电或异常退出损稿。
2. **正文纯文本无侵入**：小说正文保持纯文本；词库高亮、角色悬浮卡等通过动态装饰层或外挂独立文件实现。
3. **严格冲突冻结与敏感隔离**：离线文本/JSON 冲突保持本地主文件不动、云端版本落盘 `.conflict.remote.<ts>.*` 副本并冻结全库同步，交由冲突窗完成「本地 / 云端」完整二选一（弃选侧进历史快照）；WebDAV 凭证仅存系统安全存储，运行日志独立存 `<appDataDir>/logs/`，严禁写入工作区或上传云端。
4. **可演进的数据与接口**：持久化 JSON 统一带 `schemaVersion` 与 `extensions`；同步（`SyncProvider`）、导入导出（`Exporter`/`Importer`）与编辑器扩展面向接口设计。
5. **WebDAV 防限流**：基于云端 `sync-manifest.json` 单次比对差异，配合防抖节流与 429 指数退避，兼容坚果云免费版。
6. **文案直白脱敏**：界面文案与占位符优先清晰直白的功能描述；测试与示例数据彻底脱敏（「测试作品」「角色甲」等中性词），严禁出现真实个人或特定创作专有名词。
7. **参考成熟软件做减法（交互阻断优先于复杂竞态）**：对标 Obsidian / Joplin / Scrivener / VS Code 等成熟方案；凡可通过交互层阻断并发的场景（批量排版/替换/删除、异步加载表单、切换预览、退出同步、快照恢复、导入导出、云端清理等），优先采用按钮/表单禁用态、轻量全屏操作锁或执行期禁关从源头防止并发误触，而非在业务层堆叠复杂的竞态状态机。

## 高危模块防踩坑护栏

1. **编辑与异步状态收口**：同类编辑器的自动保存与退出/切后台刷盘须复用统一机制并接入全局 Flush 注册表，禁止组件内私写裸 `setTimeout` 防抖；异步切换/加载/检索必须带递增序号（`seq`）守卫；跨文档复用编辑器须隔离撤销历史。
2. **并发锁序与两阶段事务**：后端写操作严格遵循单向无环锁序（`book -> workspace -> snapshot`），网络 I/O 期间零持锁；删除、覆盖或替换资源须坚持「先写新/留底备份 → 原子提交索引 → 最后删旧」，绝不静默吞错返空覆写原稿。
3. **外部边界默认防御**：路径解析、URL、ZIP、正则、Markdown 渲染、HTTP 响应与原生桥接默认执行「白名单校验（含 Windows 盘符与路径组件）+ 体积/数量上限 + 失败不毁原数据」；生产 Rust 严禁新增 `.unwrap()` / `.expect()` / `panic!()`，前端严禁引用未定义 CSS 变量。
4. **负向单测、组件交互测试与全仓自动守卫**：高危改动（自动保存、同步合并、快照/回收站、导入导出、安全边界）须补至少 1 条负向用例（失败、取消、并发、畸形输入）；Vue 组件交互单测统一使用 `@vue/test-utils` + 文件头 `// @vitest-environment jsdom`（按需启用，纯逻辑单测保持默认 `node` 环境），严禁手写假 DOM 或 `createRenderer` 模拟宿主、也不要用源码字符串匹配替代运行时交互验证；模式性缺陷（未定义 CSS 变量、触屏裸 `:hover`、IME 合成态回车、浮层/过渡壳契约等）须立即固化为全仓自动扫描静态守卫（`import.meta.glob` / AST 遍历），严禁手写易漏文件白名单或靠人工记忆兜底。
5. **单文件膨胀控制**：单个 Vue 组件或 Rust 模块超过约 600 行时，新增复杂逻辑优先拆出独立 composable 或子模块。
6. **强类型边界与穷尽分派（禁止裸字符串拆分支）**：跨模块共享的文档类别、作用域或路径分类（如同步路径目标、大纲 `OutlineScope`、快照目标等）须在边界入口一次性解析为强类型枚举并直接向下传递，严禁将已解析枚举退化为裸字符串或在下游手写 `split`/`strip_prefix` 猜分支；相关分派须使用穷尽 `match`（严禁以 `_ =>` 吞掉未处理变体），发现旧裸字符串口子时直接重构替换而非叠补丁，并配齐覆盖全变体的表驱动单测与防倒退静态守卫。

## Git 提交、发布与双端自动构建约定

- **Git 提交信息**：标题与正文尽量使用中文，常见英文工程词（`feat`/`fix`/`docs`/`refactor`/`release`/`CI`/`IPC`）可保留。
- **严禁发版时在本地构建安装包**：Windows（NSIS）与 Android（APK）安装包一律走 GitHub Actions（`.github/workflows/release.yml`），不要本地执行 `npm run tauri build` / `tauri:build:win`（除非明确排查打包问题）。
- **标准发版流程**：
  1. `npm run version:bump -- <X.Y.Z|patch|minor|major>` 同步版本号并自检（支持 `--dry-run`）。
  2. 本地快速校验：`npm run version:verify`、`npm run typecheck`、`$env:CI=''; npm run test`（POSIX 为 `CI= npm run test`）、`npm run build`、`cargo test --lib --manifest-path src-tauri/Cargo.toml`、`cargo clippy --workspace --lib --manifest-path src-tauri/Cargo.toml -- -D warnings`。
  3. 回写 `docs/changelog.md` 与 `docs/progress.md`，提交并推送 `main`。
  4. `git tag -a --cleanup=verbatim vX.Y.Z` 写入面向用户的简明中文更新日志并推送触发云端发版（`--cleanup=verbatim` 保留 Markdown `###` 标题，流水线自动提取 Release 说明；事后可用 `gh release edit` 微调）。

## 文档地图

| 文件 | 定位与职责 |
| :--- | :--- |
| `docs/design.md` | 需求与架构设计总纲（项目真理源；架构调整时原地修订） |
| `docs/progress.md` | 当前版本状态与对话确定的后续计划 |
| `docs/interfaces.md` | 现行 Tauri IPC 命令、核心数据 Schema 与后端 Trait 台账 |
| `docs/changelog.md` | 近期功能演进、接口变更及废弃原因记录 |
| `docs/archive/` | 历史阶段变更归档目录（日常开发无需加载） |
| `docs/issues.md` | 日常问题清单与功能灵感收集本 |

## 跨对话协作与文档维护约定

- **开工同步与当场回写**：新对话承接开发前按需查阅 `docs/design.md` 、 `docs/interfaces.md`与 `docs/progress.md`；凡改动涉及现行文档（含 `AGENTS.md`）记载的架构、接口、工程约定或阶段状态，同轮同步回写并在回复中列出更新清单。
- **规划与执行纪律**：
  - **存量接线与异常边界共检**：复杂 `/plan` 定稿前须在计划正文内附带两节——①「存量接线清扫清单」（涉及 `z-index`、快捷键/返回栈、动画过渡壳、落盘事务等横切机制时，先全仓排查旧代码平行实现并明确退场/升级点）；②「异常与极端边界清单」（写盘失败、快速切页/连点、弱网限流、Android 切后台/强杀、大书压力），无需单独新建文件。
  - **按需拆分会话**：复杂 `/plan` 定稿转入编码或完成大型里程碑后，主动建议先提交再新开干净对话。
  - **写审分离**：完成高危域大改（自动保存、同步合并、导入导出、快照/回收站、安全/CSP/更新器、Android 原生插件）并通过单测后，主动提醒另开干净对话或独立只读审查做竞态与边界体检。
  - **双端真机核验**：涉及 Android 原生插件、IME/手势/返回栈、SAF 导出、CSP 或 Windows 关窗/自动更新时，交付总结明确区分「自动化已验」与「需真机实测」的 2–3 条最短步骤。
- **文档瘦身红线**：`AGENTS.md` ≤ 150 行，`docs/progress.md` ≤ 80 行，`docs/interfaces.md` 与 `docs/design.md` 只记契约、协议与不变量（不抄源码像素/菜单/常量细节）；移除废弃接口或方案时在 `docs/changelog.md` 留一条简明记录，超约 300 行时将较早阶段归档至 `docs/archive/`。

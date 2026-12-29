# 包 1 & 包 2 代码审查修复记录（fix1）

> **日期**：2026-12-29  
> **范围**：基于包 1（基础设施、Bug 清扫与设置页升级）与包 2（双端本机自定义字体）的独立代码审查结果，完成全部 High / Medium / Low / Nit 问题修复与架构收口。

---

## 一、核心架构与交互改造

### 1. 自定义字体改为「先校验再落盘（零备份回滚）」
- **问题根因**：
  1. 原实现先由 Rust 直接覆盖 `<appDataDir>/fonts/custom-font.*` 与 `meta.json`，再交由前端 `FontFace.load()` 解析；若新文件通过了 4 字节魔术头但内部字形表损坏，前端解析失败后会调用 `clearCustomFont()`，连带销毁原本完好的旧字体。
  2. 同扩展名替换时若 Phase 2 写入 `meta.json` 失败，会导致磁盘字体二进制与元数据失配。
- **修复方案**：
  - **Rust 端结构校验与内存候选流程**（`src-tauri/src/storage/font.rs`, `src-tauri/src/commands/font.rs`, `src-tauri/src/lib.rs`）：
    - 升级 `validate_font_bytes`：除 `32 MiB` 上限与魔术字节外，新增 TTF/OTF SFNT 表头目录长度校验（`numTables ∈ [1, 256]` 且 `12 + numTables * 16 <= len`）与 WOFF2 48 字节头部字段校验（`flavor`、`declared_len`、`numTables`）。
    - 将原直写命令 `import_custom_font` 演进为「选文件并校验入内存候选 → 前端直读候选字节并执行 `FontFace.load()` 验证 → 验证通过后原子提交 / 失败即丢弃释放」：`pick_custom_font_candidate`、`read_custom_font_bytes(token?)`、`commit_custom_font_import(token)`、`discard_custom_font_import(token?)`（IPC 总数 100 → 102）。
    - 落盘文件名改为版本化唯一命名 `custom-font-<ulid>.<ext>`（白名单同步兼容旧 `custom-font.{ttf,otf,woff2}`）：严格执行「写新唯一文件 → 原子提交 `meta.json`（失败则仅删新文件，旧文件与旧索引 100% 完好）→ 清理历史旧字体文件」，无需备份与回滚逻辑。
  - **前端先验后提交与竞态隔离**（`src/stores/ui/useCustomFont.ts`, `src/stores/ui/useAppearanceSettings.ts`, `src/types/models.ts`, `src/api/tauri.ts`）：
    - 从原 712 行的 `useAppearanceSettings.ts` 拆出独立 `useCustomFont.ts`（`useAppearanceSettings.ts` 回落至 ~510 行，符合单文件膨胀护栏）。
    - 分离 `loadCustomFontFace` 与 `activateCustomFontFace`：仅当 `FontFace.load()` 校验通过、且 `seq === customFontSeq`、且 `commitCustomFontImport` 成功后才切换 `document.fonts` 与 store 状态；校验失败仅调用 `discardCustomFontImport(token)`，原有字体、元数据与 `fontPreset` 纹丝不动。
    - 记住初始化时注册的 `onFallback` 回调，运行期文件被外部删除并切换回 `custom` 时，自动置空过期 `customFontInfo`、回退「系统黑体」并弹出提示；异步失败前若用户已切离 `custom` 则静默不误报。

### 2. 重构自定义字体导入时机与常驻管理区
- **问题根因**：原设计在未导入字体时就把「自定义字体」放入正文字体下拉框，且 `SettingsEditorPage` `onMounted` 重复调用 `initCustomFont({ onFallback })`，导致选中后未导入即退出再进入时误触发「本地自定义字体文件不存在」回退报错。
- **修复方案**（`src/components/lobby/settings/SettingsEditorPage.vue`, `src/components/workspace/AssistAppearanceSection.vue`, `src/components/lobby/SettingsMePanel.vue`）：
  - 「正文字体」下拉框仅在 `ui.customFontInfo` 已导入时才显示第 4 项「自定义字体」（未导入时仅保留「系统黑体 / 思源宋体 / 霞鹜文楷」）；写作快捷外观栏同步保持一致，并在 `ui.customFontLoading` 期间禁用字体快切。
  - 在「正文字体」下方**常驻**「导入本机字体」设置行：未导入时显示格式与本机隔离说明及「导入字体」按钮；已导入后显示字体文件名、体积、格式及「更换字体」+「删除」按钮（释放 10–30 MB 本机存储并收回下拉项，使用中删除自动回退「系统黑体」）。
  - `SettingsEditorPage` 仅在 `!ui.customFontInitialized` 时执行一次性初始化，不再重复触发误报；导入/删除期间向 `SettingsMePanel` 透出 `busy-change` 锁定返回，并禁用「恢复默认排版」按钮；切换字体时同步清空 `ui.customFontError`。

---

## 二、包 1 交互、层级、动画与细节修复

1. **`AppSelect` 全局监听器泄漏竞态与无障碍补全**（`src/components/common/AppSelect.vue`, `src/components/lobby/settings/SettingsSelectRow.vue`, `src/components/lobby/settings/SettingsSwitchRow.vue`）：
   - `openMenu()` 改为同步挂载 4 个 `window` 监听器并在 `await nextTick()` 后增加 `if (!open.value) return;` 守卫，彻底消除快速开关或切页卸载导致的永久全局按键劫持。
   - 增加 `Tab` 键关闭菜单、`props.disabled` 变化自动关闭及 `selectValue` 禁用态拦截。
   - 改用 Vue `useId()`；触发按钮补充 `role="combobox"` 与 `ariaLabel` / `ariaLabelledby`；`SettingsSelectRow` 与 `SettingsSwitchRow` 分别补齐 `aria-labelledby` 与 `aria-describedby`。
2. **确认弹窗层级冲突修复与触屏 `:hover` 全量收口**（`src/components/common/AppConfirmDialog.vue`, `SettingsAppearancePage.vue`, `SettingsSyncServerPage.vue`, `SettingsSyncMaintenancePage.vue`）：
   - `AppConfirmDialog` 遮罩 `z-index` 从硬编码 `320` 迁至 `var(--z-confirm)`（`330`），消除与 `--z-popover-select`（`320`）的同级冲突。
   - 将确认弹窗及全部设置子页剩余裸 `:hover` 统一收敛至 `@media (hover: hover) and (pointer: fine)`。
3. **跨上下文工作流页过渡与减弱动态效果修复**（`src/styles/base.css`）：
   - 修复 `@media (max-width: 767px)` 下 `.pk-workflow-page-*` 根元素无属性变化且 `250ms < 260ms` 导致离开动画末尾截断闪跳的问题，统一为 `background-color` 与 `transform` 同步 `260ms` 过渡。
   - 为 `.pk-tab-fade-leave-active` 增加 `pointer-events: none` 防止 60ms 淡出期间误点旧页。
   - 在 `prefers-reduced-motion: reduce` 中补全 `.mobile-left-drawer`、`.sheet-panel` 与 `.pk-spin` / `.spin` 规则。
4. **导航收口、窄屏布局与加载态区分**（`SettingsMePanel.vue`, `SettingsSyncPage.vue`, `SettingsSyncPolicyPage.vue`, `AppStateNotice.vue`, `StatsOverviewPanel.vue`）：
   - 统一将【我的】与同步子页内直接赋值 `ui.meSubpage = ...` 改为 `ui.navigateMeSubpage(...)`；WebDAV 入口补全 `role="button" tabindex="0"` 与键盘 Enter/Space 触发。
   - `AppStateNotice` 增加 `flex-wrap: wrap`、`SettingsSyncPolicyPage` `.link-btn` 加 `white-space: nowrap` 且关闭停笔同步时 `.field-row` 切为单列、`SettingsEditorPage` 预览头补 `flex-wrap: wrap`。
   - `StatsOverviewPanel` 区分首次加载中（`variant="loading"`）与无数据空态，消除首屏闪现空态文案。
5. **Rust 后端 Low / Nit 收口**（`src-tauri/src/storage/font.rs`, `src-tauri/src/commands/font.rs`, `src-tauri/src/storage/mod.rs`）：
   - Android SAF 暂存清理封装为 RAII `StagingFileGuard`（`Drop` 自动清理）；`mime_types` 补全 `font/sfnt`、`application/font-sfnt`、`application/x-font-truetype`。
   - 启动 `sweep_stale_temp_files` 顺带清扫 `<appDataDir>/fonts/` 下的超时 `.tmp` 文件。
   - `read_validated_meta_unlocked` 增加 `format`/`file_name` 匹配与磁盘实际长度 `meta.len() == info.size_bytes` 核对；`read_custom_font_bytes` 改为按实际文件长度预分配 `Vec`；`sanitize_display_name` 改用 `rsplit(['/', '\\']).next()` 统一跨平台路径截断。

---

## 三、测试补强与验证结果

### 新增/扩展自动化测试
- **Rust（`src-tauri/src/storage/font.rs`）**：覆盖版本化同/跨扩展名替换、候选 `prepare -> read_pending -> discard / commit` 流程（提交前旧字体零改动）、SFNT/WOFF2 畸形与截断头拒绝、目录/超限预检、`meta.json` 路径穿越与长度篡改拒绝、Unix/Windows 路径名清洗。
- **前端**：
  - `src/stores/ui/useAppearanceSettings.customFont.test.ts`：新增「更换损坏字体经 `FontFace.load()` 拒绝后旧字体完好」「取消选择不改状态」「慢速 `face.load()` 期间并发 `clearCustomFont` 防回写」「运行期文件被删切回时清空 `customFontInfo` 并触发提示」等 8 条用例。
  - `src/components/common/appSelectPosition.test.ts`：补齐 `combobox`、同步监听防泄漏、`Tab`/`disabled` 关闭与严格 `:hover` 守卫校验。
  - `src/stores/ui/useSidebarViewState.test.ts`：补齐同级切换方向与离开【我的】Tab 重置 `root` 用例。
  - `src/components/lobby/statsAndSettingsGuard.test.ts`：扩展为全设置域 + `AppConfirmDialog` 严格 `:hover` 守卫，以及常驻导入字体与未导入不露出自定义字体选项的回归断言。

### 全量校验结果
- `npm run typecheck`：通过
- `$env:CI=''; npm run test`：49 个测试文件 / 312 条用例全部通过（含 `scopedCssGuard`、`modalA11yGuard`）
- `npm run build`：通过
- `cargo test --lib --manifest-path src-tauri/Cargo.toml`：124 passed, 0 failed
- `cargo clippy --workspace --lib --manifest-path src-tauri/Cargo.toml -- -D warnings`：通过（零警告）

---

## 四、同步更新文档清单
- `docs/fix1.md`（新增：本审查修复记录）
- `docs/design.md`（更新 `<AppDataRoot>/fonts/` 版本化文件名说明）
- `docs/interfaces.md`（更新 `fonts/` Schema 描述与 Custom Font IPC 清单，总数 100 → 102）
- `docs/changelog.md`（同步记录包 1 & 包 2 审查收口与「先校验再落盘」接口演进）

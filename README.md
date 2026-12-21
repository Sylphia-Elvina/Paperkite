# 纸鸢 (Paperkite)

面向长篇小说创作的 **Windows + Android** 双端离线优先写作工作台，兼顾纯净无干扰的现代写作体验与全自动轻量云同步。

> 当前状态：**Phase 0 ~ Phase 4 已完成**（Windows 桌面完整创作闭环、全自动增量 WebDAV 同步与冲突合并、桌面双视图重构、Android 移动端界面适配、原生 Android Keystore 安全凭证插件与 GitHub Actions 云端 APK 打包流水线）。

## 本地开发、测试与 Windows 打包

```bash
npm install
npm run tauri:dev        # 启动桌面端热重载开发
npm test                 # 运行前端 Vitest 单元测试
npm run tauri:build:win  # 仅构建 Windows 中文 NSIS 安装程序 (.exe)
npm run tauri:build      # 构建 Windows 全套安装包（NSIS .exe + WiX .msi）
```

构建完成后，安装包位于：
- NSIS 安装程序：`src-tauri/target/release/bundle/nsis/纸鸢_<version>_x64-setup.exe`
- MSI 安装程序：`src-tauri/target/release/bundle/msi/纸鸢_<version>_x64_zh-CN.msi`

## Windows + Android 双端云端打包与发布（GitHub Actions）

项目已内置统一双端发布流水线 [.github/workflows/release.yml](.github/workflows/release.yml)，推送 `v*` 标签即可在云端自动执行前端校验、Rust 单测、Windows NSIS/MSI 打包、Android APK 打包与 SHA-256 校验，并一次性汇总发布到 GitHub Releases；也支持在仓库 **Actions → Release (Windows & Android) → Run workflow** 按需单独触发 Windows 或 Android 构建。

```bash
git tag v1.0.0
git push origin v1.0.0
```

### 免费生成自用永久签名（推荐，用于日后直接覆盖升级不丢稿）

使用本机 JDK 自带的 `keytool` 生成签名密钥（切勿提交 `.jks` 文件至仓库）：

```powershell
keytool -genkeypair -v -keystore paperkite-release.jks -alias paperkite -keyalg RSA -keysize 2048 -validity 10000
[Convert]::ToBase64String([IO.File]::ReadAllBytes("paperkite-release.jks")) | Set-Clipboard
```

在 GitHub 仓库 **Settings → Secrets and variables → Actions** 中添加以下 4 项 Secret：
- `ANDROID_KEYSTORE_BASE64`：剪贴板中的 Base64 字符串
- `ANDROID_KEYSTORE_PASSWORD`：Keystore 密码
- `ANDROID_KEY_ALIAS`：`paperkite`
- `ANDROID_KEY_PASSWORD`：密钥密码

> 若暂未配置上述 Secrets，流水线会自动降级构建可直接安装体验的调试签名 APK。

## 核心特性

- **双端对等与响应式适配**：Windows 端采用无边框多书籍/多文档标签工作台；Android 竖屏自动启用手机专属交互（底部 3 栏大厅、纯正文画布、非边缘右滑左抽屉内置设定/大纲/笔记二级页、贴合软键盘的可自定义标点栏与底部半屏抽屉）。
- **极致纯文本 + 角色词库自动高亮**：正文零格式标记；Aho-Corasick 视口实时匹配设定名与别名，桌面端悬停悬浮卡、移动端标点栏上方轻巧胶囊拉出设定预览底抽屉。
- **开放可读与防丢稿保障**：每章独立 `.txt` + 结构化版本化 JSON；原子存盘、自动增量历史快照、软删除回收站与每日字数流水。
- **内置全自动增量 WebDAV 同步**：离线优先、自带存储（BYOS），友好适配坚果云与私有 NAS；凭证由 Windows Credential Manager / Android Keystore（AES-256-GCM）系统级隔离保护，冲突永不静默覆盖并提供双端 Diff 合并。
- **实用创作工具**：单章一键复制、TXT/Markdown 正则分章导入导出、跨全书全局检索与书内批量替换。

## 技术架构

- **跨端外壳与通信桥**：Tauri v2（Windows & Android + 本地 `paperkite-keystore` 原生 Android 插件）
- **前端界面**：Vue 3 + TypeScript + Pinia
- **编辑器引擎**：CodeMirror 6（独立纯 TS 封装）
- **本地核心后端**：Rust（原子存储、历史快照、全文检索、导入导出、WebDAV 同步）

## 项目文档

- [需求与架构设计总纲](docs/design.md)
- [当前进度与待办](docs/progress.md)
- [接口与数据 Schema 台账](docs/interfaces.md)
- [变更与决策记录](docs/changelog.md)
- [项目协作规则](AGENTS.md)

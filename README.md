# Oxiwarp

![Oxiwarp Logo](Logo.png)

Oxiwarp 是一个基于 [TurboWarp Desktop](https://github.com/TurboWarp/desktop) 的桌面版 Scratch 编辑器分支。它在原有 Electron 桌面应用的基础上，新增了用 Rust 编写并编译为 WebAssembly 的 `oxiwarp-vm` 运行时，用于尝试替代默认的 JavaScript `scratch-vm` 执行项目。

> 本项目不是 TurboWarp 官方发行版。仓库中仍保留部分上游标识，例如 npm 包名、应用 ID、Linux 可执行文件名以及官网链接；详情见“已知边界”。

## 功能特性

- **桌面化 Scratch 编辑器**：基于 Electron，可离线打开与编辑 `.sb3`、`.sb2`、`.sb` 项目。
- **Rust/WASM 虚拟机**：默认优先使用 `oxiwarp-vm` 执行项目；初始化或执行出错时回退到 JavaScript `scratch-vm`。
- **扩展与插件**：集成 TurboWarp 扩展与编辑器插件资源，构建时通过 `npm run fetch` 获取。
- **项目打包器**：可将项目导出为网页或可执行文件，窗口品牌为 `Oxiwarp Packager`。
- **自定义脚本与样式**：无需重新编译应用，即可通过用户数据目录中的 `userscript.js` 和 `userstyle.css` 定制界面。
- **跨平台打包**：支持 Windows、macOS 与 Linux 的多种安装包格式。

## 环境要求

- Node.js 与 npm（仓库未声明固定 Node 版本）
- Git（用于获取子模块与生成版本信息）
- Rust 工具链与 `wasm-pack`（构建或修改 `oxiwarp-vm` 时需要）
- `wasm-opt`（Release 构建使用；若 `wasm-pack` 提示缺少，请安装 Binaryen）

## 快速开始

首次从源码运行前，请依次执行：

```bash
git clone --recursive <仓库地址>
cd <仓库目录>

npm ci
npm run fetch

npm run build:wasm
npm run webpack:compile
npm run electron:start
```

如果已经克隆过仓库但没有初始化子模块：

```bash
git submodule init
git submodule update
```

构建顺序很重要：webpack 会从根目录 `pkg/` 复制 `oxiwarp_vm.js` 与 `oxiwarp_vm_bg.wasm`。修改 Rust 代码后，必须先运行 `npm run build:wasm` 或 `npm run build:wasm:release`，再运行 webpack，否则编辑器仍会使用旧的 WASM 产物。

## 开发工作流

推荐打开两个终端：

```bash
# 终端 1：监听前端源码变化
npm run webpack:watch
```

```bash
# 终端 2：启动 Electron
npm run electron:start
```

- 修改 `src-renderer-webpack/` 后，在编辑器窗口按 `Ctrl+R` 或 `Cmd+R` 刷新。
- 修改 `src-main/` 后，需要完全退出并重新启动应用。
- `src-main/` 不经过 webpack 构建，`src-main/entrypoint.js` 是应用入口。

常用脚本：

| 命令 | 说明 |
| --- | --- |
| `npm run fetch` | 下载素材库、打包器并准备扩展资源 |
| `npm run build:wasm` | 构建 Debug 版 WASM |
| `npm run build:wasm:release` | 构建 Release 版 WASM |
| `npm run webpack:compile` | 构建编辑器前端 |
| `npm run webpack:watch` | 监听并增量构建编辑器前端 |
| `npm run electron:start` | 启动开发版应用 |
| `npm run webpack:prod` | 构建生产版编辑器前端 |
| `npm run electron:package:dir` | 生成未打包的应用目录，便于调试 |

## 生产构建

先构建 Rust 与前端产物：

```bash
npm run build:wasm:release
npm run webpack:prod
```

再使用 `electron-builder` 打包。产物默认输出到 `dist/`：

```bash
# Windows NSIS 安装包
npx electron-builder --windows nsis --x64

# Windows 便携版
npx electron-builder --windows portable --x64

# macOS DMG（通常只能在 macOS 上构建）
npx electron-builder --mac dmg --universal

# Linux Debian 包
npx electron-builder --linux deb
```

也可以使用仓库的发布脚本，支持 Windows、macOS、Linux 以及不同架构的构建矩阵：

```bash
node release-automation/build.mjs --windows --x64
node release-automation/build.mjs --debian --x64
```

注意：发布脚本不会自动执行 `build:wasm:release` 和 `webpack:prod`，调用前请先自行构建。详细说明见 `release-automation/README.md`。`--production` 会启用更新检查等发布相关行为，确认配置完成后再使用。

## 测试

Rust 虚拟机目前没有对应的 `npm test` 脚本。运行 Rust 测试：

```bash
cd oxiwarp-vm
cargo test
```

测试位于 `oxiwarp-vm/tests/`，主要覆盖项目加载、运动积木、等待积木与计数器等运行时行为。部分端到端测试依赖 `scratch-vm-develop/` 中提供的 `.sb3` 样例，样例缺失时会跳过。当前的 parity 测试主要用于验证运行时可以启动、步进和查询而不发生 panic，并不代表已经与 `scratch-vm` 达成完整的逐项行为对齐。

## 目录结构

| 路径 | 说明 |
| --- | --- |
| `src-main/` | Electron 主进程代码；`src-main/entrypoint.js` 为应用入口 |
| `src-preload/` | preload 脚本，向渲染进程暴露受控的桌面 API |
| `src-renderer/` | 无需 webpack 构建的窗口，例如设置、隐私政策、打包器与更新页面 |
| `src-renderer-webpack/` | 编辑器主体、插件与 Rust VM 桥接代码，由 webpack 构建 |
| `oxiwarp-vm/` | Rust 虚拟机 crate，包含编译器、调度器、ECS、SB3 加载器与积木实现 |
| `pkg/` | `wasm-pack` 生成的 JS/WASM 绑定与类型声明 |
| `dist-renderer-webpack/` | webpack 构建产物，包含编辑器与 WASM 静态资源 |
| `dist-library-files/`、`dist-extensions/` | `npm run fetch` 生成的素材与扩展资源 |
| `dist/` | 最终安装包与发布产物 |
| `scripts/` | 下载素材、准备扩展、生成更新日志等辅助脚本 |
| `release-automation/` | 自动构建与发布脚本 |
| `docs/` | 桌面应用网站源码 |

`dist/`、`dist-renderer-webpack/`、`dist-library-files/`、`dist-extensions/` 以及 `pkg/` 的内容均由构建生成，不应视为仓库中已有的预编译产物。

## Rust/WASM 虚拟机

`oxiwarp-vm` 是一个 Rust `cdylib`/`rlib` crate，对外提供 `JsRuntime`。Webpack 会把 `pkg/oxiwarp_vm.js` 和 `pkg/oxiwarp_vm_bg.wasm` 复制到 `dist-renderer-webpack/editor/gui/static/wasm/`，编辑器再通过 `rust-vm-adapter.js` 加载并实例化。

`rust-vm-bridge.js` 会接管 JavaScript VM 的项目加载、绿旗运行、单步执行与停止流程，并把角色变换、造型、特效、变量和输入输出数据同步回现有渲染层。若 WASM 加载、初始化或单步执行失败，应用会回退到原有的 `scratch-vm`。

默认引擎偏好保存在 `localStorage` 的 `oxiwarp:vmEngine` 键中，默认值为 `oxiwarp`。当前没有对应的设置界面；如需临时切回 JavaScript VM，可在开发者工具中执行：

```js
localStorage.setItem('oxiwarp:vmEngine', 'scratch');
```

随后刷新编辑器窗口。重新启用 Rust VM：

```js
localStorage.setItem('oxiwarp:vmEngine', 'oxiwarp');
```

## 自定义 JS 与 CSS

Oxiwarp 在以下用户数据目录中查找配置文件。由于应用身份仍沿用上游标识，目录名通常是 `turbowarp-desktop`：

| 平台 | 用户数据目录 |
| --- | --- |
| Windows（非 Microsoft Store） | `%APPDATA%/turbowarp-desktop` |
| Microsoft Store | `%LOCALAPPDATA%/Packages` 中名称含 `TurboWarpDesktop` 的目录下的 `LocalCache/Roaming/turbowarp-desktop` |
| macOS（非 Mac App Store） | `~/Library/Application Support/turbowarp-desktop` |
| Mac App Store | `~/Library/Containers/org.turbowarp.desktop/Data/Library/Application Support/turbowarp-desktop` |
| Linux（非 Flatpak/Snap） | `~/.config/turbowarp-desktop` |
| Linux Flatpak | `~/.var/app/org.turbowarp.TurboWarp/config/turbowarp-desktop` |
| Linux Snap | `~/snap/turbowarp-desktop/current/.config/turbowarp-desktop` |

在该目录创建：

- `userscript.js`：自定义 JavaScript
- `userstyle.css`：自定义 CSS

完全退出所有窗口并重新启动应用后生效。

## 常见问题

### Linux 提示 SUID sandbox helper 配置错误

部分 Linux 发行版会在开发模式下报 `The SUID sandbox helper binary was found, but is not configured correctly`。可以临时启用非特权用户命名空间，重启后设置失效：

```bash
sudo sysctl -w kernel.unprivileged_userns_clone=1
sudo sysctl -w kernel.apparmor_restrict_unprivileged_userns=0
```

如果你的发行版没有使用 AppArmor，可以忽略第二条命令。正式打包版本不受此开发模式问题影响。

### 编辑器提示 WASM 模块不可用

请确认已安装 Rust 与 `wasm-pack`，并按正确顺序重新构建：

```bash
npm run build:wasm:release
npm run webpack:prod
npm run electron:start
```

也可以查看浏览器控制台中带有 `[OxiWarp]` 前缀的日志，确认 WASM 加载与 VM 桥接状态。

## 已知边界

- 项目品牌在源码中并不完全一致：打包产物使用 `Oxiwarp`，部分日志使用 `OxiWarp`，`package.json` 名称仍为 `turbowarp-desktop`。本 README 统一写作 `Oxiwarp`。
- 应用 ID 仍为 `org.turbowarp.desktop`，Linux 可执行文件名仍为 `turbowarp-desktop`，Microsoft Store 配置仍使用 TurboWarp 的身份信息。
- `package.json` 的主页、仓库、问题反馈地址，以及 `docs/` 网站源码仍指向 TurboWarp。
- 版本号与更新配置存在不一致；除非另行配置，不应假设本分支使用 TurboWarp 官方更新通道。
- Rust VM 仍处于演进阶段，加载失败或执行异常时会回退到 JavaScript VM，不能视为对所有积木和项目行为的完整替代。

## 许可证与致谢

本项目使用 GPL-3.0 许可证，详见 `LICENSE`。

项目基于 [TurboWarp Desktop](https://github.com/TurboWarp/desktop)，而 TurboWarp Desktop 的部分代码基于 [LLK/scratch-desktop](https://github.com/LLK/scratch-desktop)。感谢 TurboWarp 与 Scratch 社区的相关工作。

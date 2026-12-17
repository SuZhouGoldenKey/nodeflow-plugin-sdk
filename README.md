# NodeFlow Plugin SDK

NodeFlow 原生插件 SDK。插件可独立编译，运行时安装到支持同一 ABI 的 NodeFlow 宿主。宿主应用及其源码不在此仓库。本版本从 NodeFlow 2.1.5 提取，兼容目标为 ABI 1.0。版本标识不代表已发布到 crates.io。

Standalone SDK for NodeFlow native plugins. The workspace does not depend on the main NodeFlow repository. Built plugins still require a compatible NodeFlow host.

[SDK 开发手册](docs/SDK_GUIDE.md)：从独立项目配置、能力调用到双语资源和发布验收。

## 快速开始 / Quick start

需要 Rust 工具链。具有当前 SDK 仓库访问权限即可下载源码；不需要 NodeFlow 主仓库权限。当前 SDK 仓库仍为私有，公开分发和许可证需单独确认。

~~~sh
cargo test --locked --workspace
cargo build --locked --profile plugin -p example-number-plugin
~~~

`examples/number` 是一个纯计算示例，不读文件、不联网、不启动进程，也不依赖宿主能力库。产物为 `target/plugin` 中本平台的动态库。只把测试插件装到隔离的插件目录；原生插件在宿主进程中运行，只加载可信二进制文件。

## SDK 分层

| Crate | 用途 |
| --- | --- |
| `nodeflow-plugin-abi` | C ABI 表、版本、状态和数据契约。 |
| `nodeflow-plugin-types` | 节点清单、端口、值和插件内的注册表。可在消费方 Cargo 依赖中将它别名为 `flow-core`，沿用已有插件的导入。它不是宿主的执行引擎。 |
| `nodeflow-plugin-sdk` | 导出宏、帧编码和调用宿主能力的接口。已有的 `nodeflow_plugin_sdk::flow_core` 路径仍指向插件类型。 |
| `node-support` | 可选的参数、转换及处理函数辅助工具。 |
| `process-client` | 可选的进程能力客户端，只转发给宿主；不包含进程后端。 |

工作流执行、调度、缓存、工作区沙箱、宿主能力后端、加载器、桌面和 CLI 均不随 SDK 发放。ABI 1.0 不把宿主取消令牌跨边界传给插件；SDK 不承诺用原生插件替代宿主级取消或进程隔离。

## 发布前核对

仅在审阅源码范围、授权及许可证文本后才改变仓库可见性或发布 crate。应用与插件源码分离不改变现有安装、权限策略或发行包。接口来源和维护过程见 [PROVENANCE.md](PROVENANCE.md)。

# NodeFlow 插件 SDK 开发手册

适用范围：从 NodeFlow 2.1.5 拆出的 SDK，目标为 ABI 1.0。本手册面向编写 Rust 节点插件的开发者。SDK 仓库目前为私有：**编译需要 SDK 的只读权限，不需要 NodeFlow 主仓库权限；使用已编译插件只需要兼容的 NodeFlow 宿主。**

## 目录

1. [五分钟上手](#五分钟上手)
2. [在自己的仓库创建插件](#在自己的仓库创建插件)
3. [节点接口与数据](#节点接口与数据)
4. [调用宿主能力](#调用宿主能力)
5. [中英文界面与帮助](#中英文界面与帮助)
6. [测试与兼容性](#测试与兼容性)
7. [打包与交付](#打包与交付)
8. [常见问题](#常见问题)
9. [API 索引](#api-索引)

## 五分钟上手

### 1. 准备环境

- 安装 Rust/Cargo 和本平台原生链接器。工作区声明 `rust-version = "1.86"`，仓库使用 stable 工具链。优先使用与 CI 相同的工具链；Rust SDK 能编译不等于每个操作系统版本都已验证。
- 准备兼容的 NodeFlow 2.1.5 桌面端或 `node-flow-cli`，以及宿主分发包中与架构匹配的基础数据插件（`builtin.values`）。翻倍节点本身不依赖额外宿主能力，演示工作流用基础数据插件提供输入常量。
- 在 Git 中配置你已有的 SDK 只读访问凭据。可用 `CARGO_NET_GIT_FETCH_WITH_CLI=true` 让 Cargo 使用系统 Git 的凭据配置。不要把令牌写进 URL、Cargo.toml 或测试日志。

### 2. 编译仓库示例

在 SDK 仓库根目录运行：

```sh
cargo test --locked --workspace
cargo build --locked --profile plugin -p example-number-plugin
```

`examples/number` 中的源码不需要 OpenCV、模型、网络服务或设备。默认产物位于 `target/plugin/`：

| 平台 | 示例二进制 |
| --- | --- |
| Windows | `example_number_plugin.dll` |
| macOS | `libexample_number_plugin.dylib` |
| Linux | `libexample_number_plugin.so` |

文件名来自 Cargo 的库目标，不是插件 ID。产物必须与**宿主进程**的 OS 和 CPU 架构匹配，例如 Apple Silicon 原生宿主使用 arm64 动态库，不能混装 x64 版本。

### 3. 在隔离目录加载并运行

新建空的测试插件目录。只复制匹配架构的 `nodes_values_plugin` 动态库（文件名可能带 `lib` 前缀）和刚生成的示例动态库；不要覆盖正式安装。使用本地兼容的 CLI，从 SDK 仓库根目录运行（Windows 上使用对应的 `.exe`，路径中有空格时加引号）：

```sh
node-flow-cli plugins /absolute/path/to/test-plugins --no-capabilities
node-flow-cli manifest --plugins /absolute/path/to/test-plugins --no-capabilities --output catalog.json
node-flow-cli validate examples/number/workflow.json --plugins /absolute/path/to/test-plugins --no-capabilities
node-flow-cli run examples/number/workflow.json --plugins /absolute/path/to/test-plugins --no-capabilities --output summary.json
```

预期插件列表有 `example.number`，目录里有 `example.number.double`。工作流输入 21，结果 `nodes.double.output` 的 `value_type` 为 `number`，`text` 为 `42.0000`。单独运行 `validate` 不会执行节点。这里使用 `--no-capabilities` 验证纯计算插件不需要任何宿主能力；它不是原生代码的系统沙箱。

要在桌面查看，在启动宿主前把 **启动进程的** `NODEFLOW_PLUGIN_DIR` 指向测试目录，不要在正式安装目录操作。新目录**替代**默认目录，不是追加搜索路径。关闭该测试进程并按平常方式启动，即可恢复原有插件目录。双语帮助安装见[后文](#中英文界面与帮助)。

## 在自己的仓库创建插件

在新的空目录执行 `cargo init --lib --name my-nodeflow-plugin`，然后将 `Cargo.toml` 改成：

```toml
[package]
name = "my-nodeflow-plugin"
version = "0.1.0"
edition = "2021"

[lib]
crate-type = ["cdylib"]

[dependencies]
nodeflow-plugin-sdk = { git = "https://github.com/SuZhouGoldenKey/nodeflow-plugin-sdk.git", rev = "c3f56a5f1f071cd8004afd6a361a4ff50dcec8cc" }

[profile.plugin]
inherits = "release"
panic = "unwind"
```

复制[翻倍节点的完整源码](../examples/number/src/lib.rs)到 `src/lib.rs`。首次 `cargo generate-lockfile`，提交生成的 `Cargo.lock`，之后使用 `cargo test --locked` 和 `cargo build --locked --profile plugin`。本例固定到已验证的 SDK 提交；不要把生产依赖指向随时可能移动的分支。首次构建需要 SDK 和依赖下载权限，缓存齐全后可以离线构建。

正式开发时，把示例中的插件 ID `example.number`、域 `example` 和节点 kind `example.number.double` 换成自己管理的命名空间。**已发布 ID、kind、端口名是持久化标识，不能当作界面文案随意改名。** 不要使用 `builtin.*` 给新第三方插件命名，也不要让两个库导出同一个插件 ID。

现有插件若有 `use flow_core::*`，可把 SDK 的 `nodeflow-plugin-types` 依赖在 Cargo 中别名为 `flow-core`；新插件直接从 `nodeflow_plugin_sdk::flow_core` 导入即可。这是插件侧类型，不提供宿主 `Engine`、`GraphDocument` 或沙箱等接口。

## 节点接口与数据

| 接口 | 如何使用 |
| --- | --- |
| `NodePlugin::manifest` | 给出插件 ID、语义化版本、显示名与域。用 `env!("CARGO_PKG_VERSION")` 保持编译版本一致。清单的 `nodes` 由注册表生成，不用维护第二份节点列表。 |
| `NodePlugin::register` | 使用 `registry.register(definition, Arc::new(processor))` 注册。重复 kind 会返回错误。 |
| `NodeDefinition` | 描述 kind、名称、分类、说明、输入/输出端口及 `params_schema`。端口名和参数键用于图文件，不需要随语言改变。schema 用 JSON 值描述编辑器参数；仍应在执行时检查实际输入和值域。 |
| `Processor::process` | 从 `InputMap` 按端口名读 `Value`，返回 `Ok(OutputMap)` 或 `Err(String)`。并行分支可能同时调用处理器，处理器必须满足 `Send + Sync`。 |
| `Processor::cacheable` | 默认 `false`。只有同输入、同参数必定得到同结果且没有副作用的处理器才应返回 `true`；读取环境变量、文件、网络、设备或调用外部程序都不应缓存。 |
| `export_plugin!(crate::YourPlugin)` | 在动态库中导出入口，处理 ABI 表、输入输出帧、内存释放和 panic 转换。每个库使用一次。 |

### 端口与参数

- 用 `PortSpec::input`、`input_optional` 和 `output` 声明端口。可选输入缺失时不要用下标强取，也不要把错误类型当成缺省值。
- 端口支持 Number、String、Bool、Image、Color、Rect、Point、Frame、Match、Affine、Array 和 Any。数组用 `Value::array` 构造，使用 `as_array` 读取；`Any` 是端口类型，实际数据仍是具体的 `Value` 变体。
- 数值用 `f64`。处理非有限数、溢出、尺寸不符或数据过大时返回清晰错误；图像的宽高、通道和字节长度要相符。JSON 参数和端口数据分开传，不能依赖编辑器自动填值来保证所有调用都合法。
- 常用辅助函数可选用 `node-support`。例如纯计算用 `fn_processor`，有副作用或读外部状态用 `fn_processor_uncached`。不要在错误字符串中包含密钥或不必要的用户数据。

### ABI 与运行约束

宿主加载动态库后调用入口、协商能力并读取目录；执行时由 ABI 帧传输参数及端口值。Rust 对象不会作为跨库 ABI 直接共享。普通节点作者不需要自行构建指针或释放跨库内存。低层参考见[ABI 定义](../crates/nodeflow-plugin-abi/src/lib.rs)和[帧实现](../crates/nodeflow-plugin-sdk/src/wire.rs)。

构建请保留 `panic = "unwind"`。SDK 可以将回绕的 Rust panic 转成错误状态，但不是崩溃隔离：原生插件和宿主同进程运行。ABI 1.0 不把宿主取消令牌传给运行中的原生节点；耗时调用应由自己的受支持能力设置超时，不承诺运行中立即终止。不要以 panic 代替正常的输入校验。

## 调用宿主能力

宿主能力是由 NodeFlow 提供且可由策略限制的接口，不是插件自带的授权。举例：进程节点可使用 SDK 仓库的 `process-client`，不需要在插件中实现进程后端。

1. 在运行时清单上用 `.requiring("process")` 声明依赖。若缺少该能力，用 `process_client::available()` 检查并跳过依赖它的节点注册。清单声明本身不会赋予权限。
2. 调用受支持客户端方法，例如 `process_client::env_get("NODEFLOW_DEMO_MESSAGE", Some("demo-unset"))`。返回文本值以及环境变量是否存在；示例只读取专用、非敏感变量，不执行外部命令。
3. 集成测试分别验证能力可用、未安装和被拒绝。要单独授权进程能力，可在 CLI 传 `--allow process`；用 `--no-capabilities` 验证能力关闭后不会注册依赖它的节点。按用例设置适当的工作区范围。
4. 其他宿主能力的存在和操作契约取决于宿主版本。优先使用匹配的客户端；只有确认操作名、参数和返回格式后，才使用低层 `capability::invoke_op`。不要在能力被拒绝时改用直接访问系统的方式执行同一个操作。

完整的能力插件消费例子见[进程插件](https://github.com/SuZhouGoldenKey/nodeflow-plugin-process)和 [process-client 源码](../crates/process-client/src/lib.rs)。普通作者无需使用面向能力后端的 `define_capability!` 宏。

## 中英文界面与帮助

这是两个不同层次：节点名称、分类、参数标签随**运行时清单**注册；Markdown 和工作流示例随**插件包**提供。

### 节点目录翻译

在库源码所在目录放 `i18n.json`，通过 `.with_i18n_json(include_str!("i18n.json"))` 加入运行时清单。例如：

```json
{
  "domain": { "zh": "示例", "en": "Example" },
  "nodes": {
    "example.number.double": {
      "zh": { "label": "数值翻倍", "category": "示例", "description": "将有限数乘以二。" },
      "en": { "label": "Double a number", "category": "Example", "description": "Multiply a finite number by two." }
    }
  }
}
```

需要翻译参数时用每节点的 `params`（参数键 → 文案）和 `options`（参数键 → 选项值 → 文案）；共享参数文案在顶层 `params`，分组在顶层 `groups`。翻译不改参数键或枚举值。嵌入的翻译 JSON 不能有语法或结构错误；测试至少调用一次 `manifest()`。

### 动态库旁的帮助资源

把[数值示例帮助目录](../examples/number/plugin-help/example.number/)复制到测试插件目录，最终布局如下（使用当前系统的动态库）：

```text
test-plugins/
  libexample_number_plugin.dylib
  libnodes_values_plugin.dylib
  plugin-help/
    example.number/
      manifest.json
      docs/
        guide-zh.md
        guide-en.md
      examples/
        double-zh.json
        double-en.json
```

[可用的清单示例](../examples/number/plugin-help/example.number/manifest.json)使用 `schemaVersion: 1`，`pluginId`、`pluginVersion` 必须与二进制实际注册的 ID 和版本完全一致。文档和示例各有唯一的 `id`；同一内容用相同的 `translationKey` 配对中英文，`language` 为 `zh` 或 `en`。当前语言没有版本时显示已提供的版本。旧的 `-zh` / `-en` ID 约定仍可配对，但新包建议显式写键。

- 文档的 `path` 是清单目录内的 Markdown 路径。可在 `images` 中列出允许使用的包内 PNG、JPEG、GIF 或 WebP。不要依赖 HTML、外部链接跳转或自动加载远程资源。
- 示例的 `path` 指向工作流 JSON；`requires` 按插件 ID 列出依赖和语义化版本约束，例如 `{"pluginId":"builtin.values","version":"=0.1.12"}`。跨插件依赖必须声明，内嵌子流程也算。建议写上所属插件，并尽量只依赖所属插件和基础数据节点。
- 需要包内素材时，在该示例的 `assets` 中声明相对路径，例如 `assets/sample.png`，并在节点参数中使用 `plugin-asset:assets/sample.png`。这是输入路径解析，不是授权；打开示例不会运行，也不会改写输出路径。禁止使用指向包外的路径或符号链接。
- 资源上限（NodeFlow 2.1.5）：清单 256 KiB；单个 Markdown 512 KiB；单张图片 1 MiB、每文档图片共 4 MiB；单个工作流 2 MiB。清单最多 128 篇文档、256 个示例。大模型或大样本不要嵌在帮助文档中。

重新启动使用测试目录的桌面端。在 **帮助 → 文档 → 插件文档** 和 **帮助 → 示例** 中查找数值示例，切换界面语言验证显示。打开示例只把工作流送到画布；运行由用户单独操作。CLI 的 `plugins` 和 `manifest` 验证节点加载，不显示帮助界面。

## 测试与兼容性

| 测试层 | 建议检查 |
| --- | --- |
| Rust 单元测试 | 正常值、缺少必需输入、错误类型、边界数值、错误提示和缓存标志。 |
| SDK / ABI | `cargo test --locked --workspace` 运行目录、帧和 ABI 测试。ABI 表、帧或宏改动需要同版本真实宿主复验。 |
| 宿主集成 | 在隔离目录验证未安装、已安装和能力拒绝；对实际工作流运行 `plugins`、`manifest`、`validate`、`run`。使用合成输入和假凭据。 |
| 桌面帮助 | 对照目标平台，验证两种语言、缺少翻译时的回退、缺少依赖时的提示、打开示例不自动运行。 |
| 平台发布 | 每个目标 OS/CPU 分别构建并验证加载。某个平台能编译不代表另一个平台已经跑通，也不代替原生桌面 UI 验收。 |

区分三类版本：

1. **ABI 版本**决定接口表和帧能否交互。目标版本为 1.0，实际支持以宿主和 SDK 接口契约为准；不能仅凭主版本相同就跳过验证。
2. **插件版本**来自 Cargo 包版本。只有验证旧工作流的 kind、端口和参数仍可用后，才用 `.compatible_with_workflows_from("旧版本")` 声明兼容。未兼容时提供迁移说明。
3. **插件帮助清单版本**的 `schemaVersion` 当前为 1。它的 `pluginVersion` 仍须与已加载插件的当前版本精确相同，不能用范围。示例 `requires` 才使用版本约束。

## 打包与交付

- 每个平台单独打包。ZIP 解压后的顶层应直接包含当前平台的动态库和 `plugin-help/<pluginId>/`，不要再套一层目录。不要混入其他 OS 的动态库或第二份同 ID 插件。
- 记录版本、兼容宿主版本、目标 OS/CPU、SDK 提交和 SHA-256。安装前核对来源及哈希。原生库只从可信发布者安装；不要为了让库加载而关闭系统防护。
- 更新或移除前关闭测试宿主，移走该插件的动态库和同名帮助目录再重开。保留原工作流和原发行包。适配、签名和重新分发按组织要求处理；SDK 仓库或 crate 的公开发布须先核对许可和源码范围。
- 发布前运行 `cargo fmt --all -- --check`、`cargo test --locked --workspace` 和目标平台的宿主验收。对打开示例、未授权路径、隐藏凭据和有副作用的节点，做正常与拒绝两种用例。

## 常见问题

| 现象 | 优先检查 |
| --- | --- |
| Cargo 显示仓库不存在或认证失败 | SDK 目前私有，确认凭据有 SDK 的只读权限、Cargo 使用正确 Git 凭据及 rev 拼写。不需要开通 NodeFlow 主仓库。 |
| 目录里有库但没节点 | 用 `plugins` 查看实际加载目录、插件 ID、ABI、目标架构和缺失能力。排除错误文件名后缀、重复 ID 或把库放进多套的一层文件夹。 |
| 节点显示了，帮助没有 | 检查 `plugin-help/<pluginId>/manifest.json`、精确插件版本、相对路径和文件类型；安装资源后重开桌面端。 |
| 示例可见但不能打开 | 检查依赖版本、工作流中各节点的插件是否都声明、输入素材是否在清单的 `assets` 里。若切到新语言才失败，核对那一份独立 JSON。 |
| 图能打开但运行失败 | 查看错误节点的 kind、必需端口、输入类型、参数值及权限。区分打开工作流、校验工作流与执行工作流。 |
| 加载了错误的插件文件 | 核对 `--plugins` 或 `NODEFLOW_PLUGIN_DIR` 是否指向隔离目录；不要同时保留随主程序安装的旧库和独立库。 |
| 其他系统能构建，本机失败 | 核对工具链和本机架构，用对应原生链接器修复。GitHub Actions 的 runner 分配错误发生在编译之前，不能用来判断源码是否通过。 |

## API 索引

运行 `cargo doc --locked --workspace --no-deps --open` 可浏览本地 Rustdoc。

- [清单、翻译与插件 trait](../crates/nodeflow-plugin-types/src/plugin.rs)
- [端口和值](../crates/nodeflow-plugin-types/src/value.rs) · [节点描述](../crates/nodeflow-plugin-types/src/node.rs) · [注册和执行 trait](../crates/nodeflow-plugin-types/src/registry.rs)
- [ABI 表与状态](../crates/nodeflow-plugin-abi/src/lib.rs) · [导出宏](../crates/nodeflow-plugin-sdk/src/lib.rs) · [能力客户端](../crates/nodeflow-plugin-sdk/src/capability.rs)
- [参数与执行辅助工具](../crates/node-support/src/lib.rs) · [进程能力客户端](../crates/process-client/src/lib.rs)
- [翻倍插件与帮助资源](../examples/number/) · [接口来源与兼容维护](../PROVENANCE.md)

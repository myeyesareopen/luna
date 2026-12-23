# Luna

Windows 10 / 11 桌面助理。双击 `Luna.exe` 后，小球停在屏幕右下角。唯一智能体运行时为 [DeepSeek Harness CLI](https://github.com/deepseek-ai/deepseek-harness/blob/master/apps/cli/README.zh.md)（DSH）。没有可用连接时仍能打开本地历史和任务记录。

## 初次运行

1. 在 Windows 10 / 11 x64 运行 `Luna_0.1.0_x64-setup.exe`，按向导为当前用户安装。安装包包含 DSH CLI 0.3.0-rc.4、Node.js 24.24.0、语音模型和 WebView2 离线安装程序。无需另装 DSH 桌面端、Node.js、npm 或 Python，无需改系统 PATH。
2. 已设置 `CODIMIXA_API_KEY` 的用户可直接打开 Luna。新电脑在「偏好设置」填写自己的 Codimixa API Key，点击「保存并连接」。密钥由 Windows DPAPI 加密后保存在当前用户的 `%LOCALAPPDATA%\Luna\codimixa.key`，同一 Windows 用户下的 Luna 档案共用，可在设置中替换或移除。环境变量优先。安装包不携带用户密钥、历史或免费额度。
3. Luna 使用 `https://api.codimixa.com/v1` 的 Responses 接口。模型调用需要联网。ACP 就绪表示本地握手成功，首次请求才会验证网关凭据和额度。
4. 网页读取可直接使用公开 URL。通用搜索需要另外配置 `DEEPSEEK_API_KEY`。电脑操作通过内置 DSH 的 `cua-mcp` 访问当前 Windows 桌面，按提示授权。独立运行环境仅隔离依赖和会话目录，电脑操作会影响真实桌面。
5. 默认从 `Luna.exe` 旁的 `dsh-runtime` 加载版本匹配的运行时，主会话和电脑控制都使用同一个私有 Node。内置文件损坏时请重新安装。仅在需要自行管理兼容 CLI 时设置 `LUNA_DSH_PATH` 为绝对路径，设置后会覆盖内置运行时。

## 使用

- 左键点击小球即可聊天，拖动小球可调整位置。空输入框右侧的向下箭头或 Esc 可以收起。全局快捷键为 Ctrl + Shift + Space，如有冲突可用系统托盘。
- Enter 发送，Shift + Enter 换行。支持中文输入法选词。聊天背景透明，自己发的消息在右侧，Luna 的回复在左侧。鼠标停在消息之间或两侧的空白处也可以滚动聊天记录。
- 右击小球或通过系统托盘的「对话、任务与设置」进入管理页。快捷键 Ctrl + 逗号 打开管理页，Ctrl + N 新对话，Ctrl + H 历史，Ctrl + J 任务。
- 不需要写特殊命令。可直接说“查一下今天的天气”“帮我整理一份周报文件”“打开记事本”。查询天气请提供城市。
- 直接问“上次的爬虫项目进展怎么样了”会核对 Luna 的项目和任务。明确问“看看 DSH 里正在做的项目”时也会查询桌面版工作区缓存。追问时可补项目名，或说“再查一次”。
- “记住，以后回答尽量简短”保存个人偏好。先选项目再记，会限定到这个项目。可在记忆页逐条移除。临时聊天仅支持提问和搜索，离开后不保留在 Luna 的聊天库。
- “新建一个项目叫周报工具”会创建目录并保存到 Luna 项目列表。也可以在项目列表里选择「新建项目」，或在同一页面输入已有目录的绝对路径。命名冲突时需要选择已有项目或换名。
- 手动选定项目后，后续任务在该项目里工作。切回「自动选择」或开始新对话会解除选择。可在锁定项目后打开偏好设置，为它添加别名。多根项目、重复目录需要手动确认目标。
- 任务详情和单次审批都在原面板内打开。收起不会中断任务。任务运行时球上显示数量，橙色感叹号表示需要你批准。在任务列表内可以追加要求、停止或核对记录。停止不回滚已发生的修改。
- 退出程序会中断活跃工作。重启后对不确定的请求只做核对，不自动重新发送。电脑操作需要本机的 Computer Use 工具可用。其他连接占用该工具时，请等它释放后继续。
- Luna 不主动显示独立的任务窗口。用户要求打开某个应用、点链接或打开文件夹时，目标应用本身仍可显示窗口。

## 语音对话

右击小球进入「偏好设置」，或右击托盘图标，勾选「本地语音唤醒」。首次安装默认关麦，之后沿用本机上次的选择。小球左下方的绿点表示已开启，橙点表示暂时不可用。无麦克风或设备断开时每 5 秒重试，也可在偏好设置里重新连接。

- 说“露娜帮我看一下今天的天气”即可连着下达指令，也可以只喊“Luna”，等小球亮起再说。声控沿用当前对话、锁定的项目以及 DSH 任务和审批流程。审批仍需在任务面板中操作。
- 唤醒后小球保持在原位，直径放大约 25%。聆听和回复时，粒子、光晕和球体大小随音量轻微起伏，思考时双环旋转。提示会避开任务栏和屏幕边缘。语音结束后小球原地缩回，期间鼠标可穿透。「减少动态效果」会简化这些动画。
- 回答播完后有 10 秒可以直接追问。说“结束对话”“再见”、按 Ctrl + Shift + M 或用托盘「结束语音」可让小球归位，保留唤醒。说“关闭麦克风”或取消勾选可关闭监听。等待或播放时麦克风已释放，此时用快捷键或托盘退出。退出语音不会撤销已提交的任务。
- 为避免串音，语音播报只跟随这一轮请求，等待超过 90 秒的任务转到聊天里查看。长答复只读开头，代码和完整内容留在对话中。
- 回复使用本机 [Kokoro v1.1 中文版的 18 号音色（zf_026）](https://k2-fsa.github.io/sherpa/onnx/tts/all/Chinese-English/kokoro-multi-lang-v1_1.html)，以 24 kHz 合成，支持中英混读。语音对话期间按需加载，追问复用，结束后释放。模型缺失或未生成音频时会尝试使用 Windows 中文语音。
- 没有麦克风也可在「偏好设置」点「预览并自检」、用托盘「预览语音对话」或运行 `.\Luna.exe --voice-preview`。Windows 合成的示例指令只用于测试唤醒、断句和转写。预览只播放一声“我在”，与日常对话中单独回复“我在”时共用内置的 18 号语音片段。预览不调用 DSH、不写聊天记录，需要 Windows 中文语音包和默认播放设备。

唤醒使用 sherpa-onnx 中英文关键词模型，短时音频缓存在内存中，命中后用 Silero VAD 和 SenseVoice 转写。音频不保存、不上传。唤醒后的指令文字和免唤醒追问与键盘输入使用相同的 DSH 服务和历史记录设置。周围人说话也可能被识别，公共环境建议关麦。

## 对话风格

Luna 默认用一句话给结论，汇报进度时说明已完成的部分和关键缺口。需要你做决定或补充信息时，她会问一个具体问题。明确要求的代码、译文、清单等仍会完整提供。

有补充资料时，Luna 会问“需要更具体的信息吗？”紧接着回复“需要”或“展开说说”，即可查看本次保留的细节，不会重新执行任务。也可以直接说“再查一次”获取新进度。任务完整结果可在 Ctrl + J 的任务详情里查看。

## 项目与会话

| 功能 | 处理方式 |
| --- | --- |
| 明确的停止、状态、审批、查看已保存详情 | 本地处理，目标不唯一时再澄清 |
| 意图判断、简短社交、记忆整理、对话摘要 | `deepseek-v4.1-flash` · `low`，隔离临时会话 |
| 咨询、翻译、分析、编程、文件任务 | `deepseek-v4.1-flash` · `xhigh`，一项任务一个持久根会话 |
| 项目进度 | `xhigh`，按范围传入只读记录，禁用文件与命令工具 |
| 联网查询 | `xhigh`，只挂载网页工具，要求成功的工具记录与来源 |
| 电脑操作 | `xhigh`，仅单独挂载 DSH Computer Use MCP，串行执行 |

Luna 使用 `dsh --profile acp` 和内嵌配置，经标准输入输出发送 JSON-RPC。每个会话都核对模型与推理档位。首次启动预热路由。不同档案与权限使用独立的 DSH_HOME，不修改用户的桌面配置。最多两个后台任务同时运行，重叠目录涉及写入时排队。追加要求会在本轮结束后执行。任务变更权限时开一个隔离会话，传入上次检查点。

新建目录位于“文档 / Luna / Projects”，未指定项目时优先复用 assistant。迁移已有项目沿用其原始路径。项目页的会话列表显示 Luna 本地保存的 DSH 会话绑定，不接管桌面版会话。桌面缓存仅供只读进度查询，默认读取当前 Windows 用户的 `.dsh\\storages`，也支持 `DSH_HOME`。最多扫描 300 条记录，缓存可能滞后。

## 数据和权限

- 普通任务使用 DSH 工作区写入模式。工具超出许可范围时可以申请单次审批。明确说“只读检查，不要修改文件”或取消任务详情里的“允许工作区写入”后，Luna 将拒绝提权。只读不会撤回已发生的改动。
- 会话结束只表明本轮已结束。工具被拒绝、请求未成功或连接中断时应核对产物。ACP 不提供完整历史回放，核对记录只确认原会话是否存在。状态不明时，检查实际修改后才能显式开启新会话，程序不会自动重发。
- Luna 的本地数据库位于 `%LOCALAPPDATA%\\Luna\\luna-dsh.db`，采用 SQLite 和 Windows DPAPI。首次启动时，按档案迁移旧版 `luna.db`，原库保留。多个档案可以在偏好设置切换。旧消息保留在本地，默认不进入新对话的模型上下文。旧任务首次从详情继续前需确认发送摘要和新指令。查询项目进度时会提供相关任务记录。项目列表从可用的历史路径重建，未曾派工的目录可手动添加。
- DSH 的独立会话位于 `%LOCALAPPDATA%\\Luna\\harness`，不受 Luna 数据库加密保护。路由、临时聊天和搜索使用独立临时目录，进程结束时清理，异常退出残留在下次启动时清理。删除聊天不会删除任务、DSH 日志或文件。
- 模型所需的文字、相关记忆、资料与工具输出通过 DSH 发送给 Codimixa。搜索、读取网页和电脑操作可能需要其他网络服务或桌面权限。不要通过对话提供密码、验证码或密钥。

## 开发

环境需要 Windows x64、Rust MSVC 工具链、Visual Studio C++ Build Tools、Windows SDK、WebView2、Node.js 和 Python 3.11+。自动安装脚本使用系统自带的 Windows PowerShell 5.1（`powershell.exe`）。项目使用 npm 锁文件和 Cargo.lock。

```powershell
Set-Location F:\luna
npm.cmd ci
npm.cmd run runtime:setup
npm.cmd run voice:test
npm.cmd run check
npm.cmd run tauri -- dev
```

首次开发或发布会运行 `runtime:setup`。语音资产和 Node.js 下载后做 SHA256 校验。DSH 依赖使用 `scripts/dsh/package-lock.json` 锁定，`npm ci` 禁用生命周期脚本，成品保留第三方许可文件。运行时目录由版本清单摘要决定，新版本在临时目录就绪后才安装，已安装版本可在更新时继续工作。清理 Cargo 产物后先重新运行准备命令。Python 仅在构建时使用。首次构建安装包还需联网获取 NSIS 和微软 WebView2 安装资源。发布前预留足够磁盘空间。

日常更新运行 `npm.cmd run release`，生成 `src-tauri/target/release/bundle/nsis/Luna_0.1.0_x64-setup.exe` 并更新根目录的开发副本。分发只需这一个安装程序。构建和校验成功后，安装脚本会等待对话请求、后台任务和待审批任务结束，让 Luna 保存数据并退出，然后替换项目根目录的 `Luna.exe` 并自动启动。请让发布命令运行到结束。若 Luna 已关闭，更新后也会自动启动。正常对话与记忆会保留，临时对话和未发送的草稿不会保留。

只编译时用 `npm.cmd run build:desktop`，产物位于 `src-tauri\target\release\luna.exe`。使用 `npm.cmd run bundle:desktop` 将已构建的版本及准备好的资源打包。手动移动开发副本时，需同时保留 `dsh-runtime` 对应版本目录和 `voice-models`。重新安装已构建的版本可用 `npm.cmd run install:desktop`。更新前的版本备份在 `src-tauri\target\Luna-previous.exe`。

```powershell
Set-Location F:\luna\src-tauri
cargo fmt --check
cargo clippy --release --all-targets -- -D warnings
cargo test --release
```

在 `src-tauri` 中运行 `cargo test --release live_ -- --ignored --nocapture --test-threads=2` 可执行真实接入测试，消耗网关额度，访问公开示例网页并在独立临时目录内验证写文件、只读限制、单次授权、PowerShell、会话续接和取消。电脑操作只测试 MCP 挂载。普通 `cargo test --release` 不调用模型。

| 文件 | 职责 |
| --- | --- |
| src/App.svelte、src/style.css | 浮球交互、透明消息卡片、管理页和任务详情 |
| src/particles.ts、src/Orb.svelte | Three.js 粒子着色器、待机动画和无 WebGL 时的降级 |
| src/SpeechStage.svelte、src/orbMotion.ts、src/speech.ts | 小球原地缩放、音量平滑和语音状态同步 |
| src-tauri/src/speech/ | 本地唤醒、断句、转写、合成、播放和语音会话 |
| scripts/dsh_setup.py、scripts/installer.py | 内置运行时版本锁定、完整性检查与 Windows 安装资源清单 |
| scripts/voice_setup.py | 下载、校验和安装语音资源 |
| src-tauri/src/main.rs | 托盘、快捷键、窗口定位和透明区域 |
| scripts/update.ps1 | 校验安装文件、通知旧进程保存退出、切换版本和验证启动 |
| src-tauri/src/dsh/ | CLI 启动、配置、ACP 传输、权限审批和事件 |
| src-tauri/src/router.rs、router/delegation.rs | 意图解析、上下文、追问匹配及项目校验 |
| src-tauri/src/activity.rs | Luna 任务和 DSH 桌面进度的只读核对 |
| src-tauri/src/voice.rs | 对话风格、进度及异常提示 |
| src-tauri/src/engine.rs | 任务队列、并发管理、历史和摘要 |
| src-tauri/src/store.rs | 本地档案迁移、项目、记忆、检查点与加密存储 |

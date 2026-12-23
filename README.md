# Luna

Windows 10 / 11 桌面助理。双击 `Luna.exe` 后，小球停在屏幕右下角。启动前请在本机 Codex 桌面版完成登录。联网和模型调用沿用本机 Codex 的账号与网络，无法完全离线工作。

## 使用

- 左键点击小球即可聊天，拖动小球可调整位置。空输入框右侧的向下箭头或 Esc 可以收起。全局快捷键为 Ctrl + Shift + Space，如有冲突可用系统托盘。
- Enter 发送，Shift + Enter 换行。支持中文输入法选词。聊天背景透明，自己发的消息在右侧，Luna 的回复在左侧。
- 右击小球或通过系统托盘的「对话、任务与设置」进入管理页。快捷键 Ctrl + 逗号 打开管理页，Ctrl + N 新对话，Ctrl + H 历史，Ctrl + J 任务。
- 不需要写特殊命令。可直接说“查一下今天的天气”“帮我整理一份周报文件”“打开记事本”。查询天气请提供城市。
- 也可以直接问“看看 DSH 里正在做的项目”“上次的爬虫项目进展怎么样了”“Codex 里有哪些项目”。没说平台时会同时核对 Codex 和本机 DeepSeek Harness（DSH）。追问时可直接补项目名，或说“再查一次”。
- “记住，以后回答尽量简短”保存个人偏好。先选项目再记，会限定到这个项目。可在记忆页逐条移除。临时聊天仅支持提问和搜索，离开后不保留在 Luna 的聊天库。
- “新建一个项目叫周报工具”会创建目录并向本机 Codex 注册。也可以在项目列表里选择「新建项目」。命名冲突时需要选择已有项目或换名。
- 手动选定项目后，后续任务在该项目里工作。切回「自动选择」或开始新对话会解除选择。可在锁定项目后打开偏好设置，为它添加别名。多根项目、重复目录需要手动确认目标。
- 任务详情和单次审批都在原面板内打开。收起不会中断任务。任务运行时球上显示数量，橙色感叹号表示需要你批准。在任务列表内可以追加要求、停止或核对记录。停止不回滚已发生的修改。
- 退出程序会中断活跃工作。重启后对不确定的请求只做核对，不自动重新发送。电脑操作需要本机的 Computer Use 工具可用。其他连接占用该工具时，请等它释放后继续。
- Luna 不主动显示独立的任务窗口。用户要求打开某个应用、点链接或打开文件夹时，目标应用本身仍可显示窗口。

## 对话风格

Luna 默认用一句话给结论，汇报进度时说明已完成的部分和关键缺口。需要你做决定或补充信息时，她会问一个具体问题。明确要求的代码、译文、清单等仍会完整提供。

有补充资料时，Luna 会问“需要更具体的信息吗？”紧接着回复“需要”或“展开说说”，即可查看本次保留的细节，不会重新执行任务。也可以直接说“再查一次”获取新进度。任务完整结果可在 Ctrl + J 的任务详情里查看。

## 项目与会话

| 输入 | 默认处理 |
| --- | --- |
| 寒暄、判断意图、记忆与已有任务管理 | gpt-6-luna · low，临时隔离线程 |
| 联网查询 | gpt-6-luna · low，实时搜索，返回来源 |
| 查项目进度、咨询、分析、翻译、写作、开发等新工作 | gpt-6.2-sol · xhigh，独立后台会话 |
| 实际操作电脑 | gpt-6.1-terra · high |
| 继续已有任务 | 恢复已存的线程、工作目录与模型档位 |

未指定项目的任务进入同一个 `assistant` 项目，每个新任务都使用独立 Codex 线程。默认项目根目录位于 Windows 文档目录下的 `Codex\Projects`。项目注册通过 App Server 完成。桌面侧栏项目列表与 App Server 可能存在差异，Luna 以服务端回读的标识和真实路径为准。

查询外部任务会启动新的只读 Sol 会话。Sol 可调用专用工具读取当前账号的 Codex 项目索引和最近的未归档会话，或本机 DSH 工作区索引与会话缓存。只给工具开放本次查询的范围。进度核查不会恢复、停止或修改被查询的会话。已明确指向 Luna 本地某个任务的状态、停止和继续指令仍直接关联该任务。

DSH 默认读取当前 Windows 用户下的 `.dsh\storages`，也支持 `DSH_HOME`。缓存可能滞后，其他 Codex 客户端的实时状态也可能不可见。扫描最多覆盖 400 条近期 Codex 会话、300 条 DSH 会话，结果会按相关性截取。查不到匹配时可提供更具体的项目名。工具返回的相关标题、最近的公开答复、活动状态等资料会随任务交给 Codex 处理。

## 数据和权限

- `%LOCALAPPDATA%\Luna\luna.db` 保存 Luna 按账号和工作区区分的加密记录。SQLite 存储，Windows DPAPI 加密正文。不要发送或保存密码、验证码等秘密。
- 本地对话摘要保留原始消息。任务按轮记录检查点，窗口占用较高时，在后续轮次开始前请求 Codex 压缩。进行中的任务最多两项，涉及同一目录写入的任务排队，电脑操作也会串行执行。
- 模型所需的消息、相关记忆或任务数据会传给 Codex 配置的模型服务。清除 Luna 对话不会删除独立的任务记录、Codex 线程或文件。客户端不读取登录令牌，不修改全局 Codex 配置。
- 启动时自动探测本机 Codex 桌面运行时。可用环境变量 `LUNA_CODEX_PATH` 指定兼容的 `codex.exe`。当前使用部分实验协议，升级 Codex 后需要验证兼容性。

## 开发

环境需要 Rust MSVC 工具链、Visual Studio C++ Build Tools、Windows SDK、WebView2 和 Node.js。自动安装脚本使用 PowerShell 7（`pwsh.exe`）。项目使用 npm 锁文件和 Cargo.lock。

```powershell
Set-Location F:\luna
npm.cmd ci
npm.cmd run check
npm.cmd run tauri -- dev
```

日常更新运行 `npm.cmd run release`。构建和校验成功后，安装脚本会等待对话请求、后台任务和待审批任务结束，让 Luna 保存数据并退出，然后替换项目根目录的 `Luna.exe` 并自动启动。请让发布命令运行到结束。若 Luna 已关闭，更新后也会自动启动。正常对话与记忆会保留，临时对话和未发送的草稿不会保留。

只编译时用 `npm.cmd run build:desktop`，产物位于 `src-tauri\target\release\luna.exe`。重新安装已构建的版本可用 `npm.cmd run install:desktop`。更新前的版本备份在 `src-tauri\target\Luna-previous.exe`。

```powershell
Set-Location F:\luna\src-tauri
cargo fmt --check
cargo clippy --release --all-targets -- -D warnings
cargo test --release
```

接入测试使用 `cargo test --release -- --include-ignored`，会消耗本机 Codex 额度、联网搜索、在 assistant 下创建并归档测试会话，首次可创建该项目。

| 文件 | 职责 |
| --- | --- |
| src/App.svelte、src/style.css | 浮球交互、透明消息卡片、管理页和任务详情 |
| src/particles.ts、src/Orb.svelte | Three.js 粒子着色器、待机动画和无 WebGL 时的降级 |
| src-tauri/src/main.rs | 托盘、快捷键、窗口定位和透明区域 |
| scripts/update.ps1 | 校验安装文件、通知旧进程保存退出、切换版本和验证启动 |
| src-tauri/src/rpc.rs | 本地 Codex 子进程、请求、事件及审批 |
| src-tauri/src/router.rs | 意图解析、上下文组装、项目校验 |
| src-tauri/src/activity.rs | 进度查询分派、Codex 与 DSH 项目和会话的只读查询 |
| src-tauri/src/voice.rs | 对话、搜索和任务共用的表达规则，以及进度和异常提示 |
| src-tauri/src/engine.rs | 任务队列、并发管理、历史和摘要 |
| src-tauri/src/store.rs | 记忆、检查点与本地加密存储 |


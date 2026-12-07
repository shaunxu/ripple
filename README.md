# ripple

用保存好的配置快速启动 splash 本地模型。

每次启动 splash 都要敲一长串参数：

```bash
splash serve --model unsloth/Inkling-2-Mini-GGUF \
  --model-dir ~/huggingface/Inkling-2-Mini-GGUF \
  --draft-model ~/huggingface/Inkling-2-Mini-DFlash2 \
  --offline --max-memory 16G \
  --served-model-name inkling-2-mini-gguf --announce-served-name
```

用 ripple 保存一次，以后一行启动：

```bash
ripple serve --load inkling
```

## 安装

```bash
brew install shaunxu/tap/ripple
```

目前只提供 macOS Apple Silicon（aarch64）版本。

## 用法

### 交互模式

```bash
ripple serve
```

列出已保存的配置，用方向键选一个直接启动；或选「新建配置」进入向导，依次填写：

| 提示 | 对应 splash 参数 |
|---|---|
| 模型目录（Tab 补全路径，支持 `~`） | `--model-dir` |
| Draft 模型目录（可留空） | `--draft-model` |
| 视觉投影器文件（自动检测模型目录中的 `mmproj*.gguf`，清空即跳过） | `--mmproj` |
| 仅文本模式（只在没有 mmproj 时询问） | `--language-only` |
| 是否离线 | `--offline` |
| 持久化缓存（重启后保留 SSD 缓存） | `--persistent-cache` |
| 最大内存，如 `16G`（可留空 = auto） | `--max-memory` |
| 模型名字（默认取目录名） | `--served-model-name` + `--announce-served-name` |
| 模型 ID（默认 `local/<目录名>`） | `--model` |
| 端口（可留空 = 8000） | `--port` |
| 最大上下文，如 `100K`（可留空 = auto） | `--max-context` |

带预填值的可选项，删除输入内容即表示不设置。填完后预览命令，可选择保存为配置并立即启动。按 Esc 或 Ctrl+C 随时退出。

`ripple serve` 一开始会在 `PATH` 中查找 `splash`，找不到就直接报错，不会进入向导或保存配置（`--dry-run` 不检查）。

### 参数模式

```bash
# 保存并启动
ripple serve --model unsloth/Inkling-2-Mini-GGUF \
  --model-dir ~/huggingface/Inkling-2-Mini-GGUF \
  --draft-model ~/huggingface/Inkling-2-Mini-DFlash2 \
  --offline --max-memory 16G --name inkling-2-mini-gguf \
  --save inkling

# 按配置启动
ripple serve --load inkling

# 视觉模型：指定投影器，并持久化缓存
ripple serve --model unsloth/Gemma-Vision-GGUF \
  --model-dir ~/huggingface/Gemma-Vision-GGUF \
  --mmproj ~/huggingface/Gemma-Vision-GGUF/mmproj-F16.gguf \
  --persistent-cache --save vision

# 本次临时覆盖参数（不写回配置）
ripple serve --load inkling --max-memory 24G --online
ripple serve --load vision --language-only --no-persistent-cache   # --language-only 会忽略配置里的 mmproj

# '--' 之后的参数原样传给 splash serve
ripple serve --load inkling -- --no-webui --port 9000

# 只打印命令，不执行
ripple serve --load inkling --dry-run
```

### 管理配置

```bash
ripple list          # 或 ripple ls
ripple rm inkling    # -y 跳过确认
```

配置保存在 `~/.config/ripple/profiles.json`（遵循 `XDG_CONFIG_HOME`；也可用 `RIPPLE_CONFIG` 指定文件路径），可直接手动编辑。`extra_args` 字段里的参数会在每次启动时追加给 splash。

ripple 启动时会用 splash 进程直接替换自身，前台运行、日志输出和 Ctrl+C 与直接运行 splash 完全一致。

## 开发

```bash
./scripts/test.sh    # fmt + clippy + 测试
```

提交信息遵循 [Conventional Commits](https://www.conventionalcommits.org/)（`feat:`、`fix:`、`perf:` 等），发版时据此计算版本号和生成 CHANGELOG。

## 发版

```bash
./scripts/release.sh --dry-run          # 预览
./scripts/release.sh                    # 按提交自动计算版本号
./scripts/release.sh --version 1.0.0    # 指定版本号
```

脚本在 main 上更新版本号和 CHANGELOG、提交 `chore(release): vX.Y.Z` 并推送；随后：

1. `release-tag.yml` 识别 release 提交，跑测试，通过后用 `RELEASE_PAT` 推送 tag；
2. tag 触发 cargo-dist 的 `release.yml`，编译 aarch64-apple-darwin、创建 GitHub Release，并用 `HOMEBREW_TAP_TOKEN` 更新 [shaunxu/homebrew-tap](https://github.com/shaunxu/homebrew-tap) 中的 `Formula/ripple.rb`。

tag 没打上时，可在 Actions → Release Tag → Run workflow 手动补发。

需要本地安装 `cargo-release` 与 `cargo-dist`，仓库 Secrets 中配置 `RELEASE_PAT`（本仓库 Contents 读写）与 `HOMEBREW_TAP_TOKEN`（homebrew-tap Contents 读写）。

## License

MIT

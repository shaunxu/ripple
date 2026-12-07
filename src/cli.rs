//! Command-line definition.

use clap::{Args, Parser, Subcommand};

#[derive(Debug, Parser)]
#[command(
    name = "ripple",
    version,
    about = "用保存好的配置快速启动 splash 本地模型",
    long_about = None
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// 启动模型（不带参数时进入交互模式）
    Serve(ServeArgs),
    /// 列出已保存的配置
    #[command(visible_alias = "ls")]
    List,
    /// 删除配置
    Rm {
        /// 配置名称
        name: String,
        /// 不确认直接删除
        #[arg(short, long)]
        yes: bool,
    },
}

#[derive(Debug, Default, Args)]
#[command(
    after_help = "'--' 之后的参数会原样传给 splash serve，例如: ripple serve --load m1 -- --no-webui"
)]
pub struct ServeArgs {
    /// 加载已保存的配置
    #[arg(long, value_name = "NAME")]
    pub load: Option<String>,

    /// 把本次参数保存为配置
    #[arg(long, value_name = "NAME")]
    pub save: Option<String>,

    /// 模型 ID（splash 的 --model）
    #[arg(long, value_name = "ID")]
    pub model: Option<String>,

    /// 本地模型目录
    #[arg(long, value_name = "PATH")]
    pub model_dir: Option<String>,

    /// Draft 模型目录
    #[arg(long, value_name = "PATH")]
    pub draft_model: Option<String>,

    /// 离线启动
    #[arg(long, conflicts_with = "online")]
    pub offline: bool,

    /// 覆盖配置中的离线设置
    #[arg(long)]
    pub online: bool,

    /// 最大内存，如 16G
    #[arg(long, value_name = "SIZE")]
    pub max_memory: Option<String>,

    /// 最大上下文，如 100K
    #[arg(long, value_name = "TOKENS")]
    pub max_context: Option<String>,

    /// HTTP 端口
    #[arg(long)]
    pub port: Option<u16>,

    /// 模型名字（--served-model-name）
    #[arg(long, value_name = "NAME")]
    pub name: Option<String>,

    /// 只打印命令，不执行
    #[arg(long)]
    pub dry_run: bool,

    /// 透传给 splash serve 的其他参数
    #[arg(last = true, value_name = "SPLASH_ARGS")]
    pub extra: Vec<String>,
}

impl ServeArgs {
    /// True when no option selects or describes a model, i.e. interactive mode.
    pub fn is_bare(&self) -> bool {
        self.load.is_none() && self.model.is_none() && self.model_dir.is_none()
    }
}

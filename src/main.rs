//! ripple — launch splash local models from saved profiles.

mod cli;
mod profile;
mod splash;
mod validate;
mod wizard;

use std::io::IsTerminal;
use std::process::ExitCode;

use anyhow::{Result, bail};
use clap::Parser;
use inquire::InquireError;

use cli::{Cli, Command, ServeArgs};
use profile::{Profile, Store};

fn main() -> ExitCode {
    let cli = Cli::parse();
    let result = match cli.command {
        Command::Serve(args) => serve(*args),
        Command::List => list(),
        Command::Rm { name, yes } => remove(&name, yes),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) if is_cancel(&e) => ExitCode::from(130),
        Err(e) => {
            eprintln!("错误: {e:#}");
            ExitCode::FAILURE
        }
    }
}

fn is_cancel(e: &anyhow::Error) -> bool {
    matches!(
        e.downcast_ref::<InquireError>(),
        Some(InquireError::OperationCanceled | InquireError::OperationInterrupted)
    )
}

fn interactive() -> bool {
    std::io::stdin().is_terminal() && std::io::stdout().is_terminal()
}

fn serve(args: ServeArgs) -> Result<()> {
    // Fail before any prompt or save when splash is missing; a dry run only
    // prints the command, so it works without splash.
    if !args.dry_run {
        splash::ensure_installed()?;
    }
    let mut store = Store::load()?;

    if args.is_bare() {
        if !interactive() {
            bail!("非交互环境下请提供 --load 或 --model-dir");
        }
        return serve_interactive(&mut store, args);
    }

    let mut p = match &args.load {
        Some(name) => store.get(name)?.clone(),
        None => Profile::default(),
    };
    apply_overrides(&mut p, &args)?;

    if p.model.is_none() {
        if !interactive() {
            bail!("缺少 --model（模型 ID）");
        }
        p.model = Some(wizard::ask_model_id(
            None,
            p.model_dir.as_deref().unwrap_or(""),
        )?);
    }

    if let Some(name) = &args.save {
        let name = validate::name(name).map_err(anyhow::Error::msg)?;
        let overwrite_ok = !store.profiles.contains_key(&name)
            || !interactive()
            || wizard::confirm_overwrite(&name)?;
        if overwrite_ok {
            store.profiles.insert(name.clone(), p.clone());
            let path = store.save()?;
            println!("已保存配置 '{name}' → {}", path.display());
        } else {
            println!("未保存");
        }
    }

    splash::launch(&p, args.dry_run)
}

/// Applies command-line options (and `--` passthrough args) on top of a profile.
fn apply_overrides(p: &mut Profile, args: &ServeArgs) -> Result<()> {
    let to_err = anyhow::Error::msg;
    if let Some(v) = &args.model {
        p.model = Some(v.trim().to_string());
    }
    if let Some(v) = &args.model_dir {
        p.model_dir = Some(validate::existing_dir(v).map_err(to_err)?);
    }
    if let Some(v) = &args.draft_model {
        p.draft_model = Some(validate::existing_dir(v).map_err(to_err)?);
    }
    // --mmproj and --language-only override each other's saved value.
    if let Some(v) = &args.mmproj {
        p.mmproj = Some(validate::existing_file(v).map_err(to_err)?);
        p.language_only = false;
    }
    if args.language_only {
        p.language_only = true;
        p.mmproj = None;
    }
    if args.no_language_only {
        p.language_only = false;
    }
    if args.persistent_cache {
        p.persistent_cache = true;
    }
    if args.no_persistent_cache {
        p.persistent_cache = false;
    }
    if args.offline {
        p.offline = true;
    }
    if args.online {
        p.offline = false;
    }
    if let Some(v) = &args.max_memory {
        p.max_memory = Some(validate::memory(v).map_err(to_err)?);
    }
    if let Some(v) = &args.max_context {
        p.max_context = Some(validate::context(v).map_err(to_err)?);
    }
    if args.port.is_some() {
        p.port = args.port;
    }
    if let Some(v) = &args.name {
        p.served_model_name = Some(validate::name(v).map_err(to_err)?);
    }
    p.extra_args.extend(args.extra.iter().cloned());

    // Paths in a saved profile may have moved since it was saved.
    for dir in [&p.model_dir, &p.draft_model].into_iter().flatten() {
        if !std::path::Path::new(dir).is_dir() {
            bail!("目录不存在: {dir}");
        }
    }
    if let Some(f) = &p.mmproj
        && !std::path::Path::new(f).is_file()
    {
        bail!("文件不存在: {f}");
    }
    Ok(())
}

fn serve_interactive(store: &mut Store, args: ServeArgs) -> Result<()> {
    if store.profiles.is_empty() {
        println!("还没有保存的配置，开始新建。");
    } else if let wizard::Choice::Existing(name) = wizard::choose_profile(store)? {
        let mut p = store.get(&name)?.clone();
        p.extra_args.extend(args.extra);
        return splash::launch(&p, args.dry_run);
    }

    let mut p = wizard::ask_profile(&Profile::default())?;
    p.extra_args.extend(args.extra);
    println!(
        "\n将执行:\n  {}\n",
        splash::format_command(&splash::build_args(&p)?)
    );

    let name = match args.save {
        Some(n) => Some(validate::name(&n).map_err(anyhow::Error::msg)?),
        None => wizard::ask_save_name(store)?,
    };
    if let Some(name) = name {
        store.profiles.insert(name.clone(), p.clone());
        let path = store.save()?;
        println!("已保存配置 '{name}' → {}", path.display());
    }

    if args.dry_run || !wizard::confirm("现在启动？", true)? {
        return Ok(());
    }
    splash::launch(&p, false)
}

fn list() -> Result<()> {
    let store = Store::load()?;
    if store.profiles.is_empty() {
        println!("还没有保存的配置。用 `ripple serve` 新建。");
        return Ok(());
    }
    for (name, p) in &store.profiles {
        println!("■ {name}");
        for (k, v) in p.fields() {
            println!("    {k:<18} {v}");
        }
    }
    println!("\n配置文件: {}", Store::path()?.display());
    Ok(())
}

fn remove(name: &str, yes: bool) -> Result<()> {
    let mut store = Store::load()?;
    store.get(name)?;
    if !yes && interactive() && !wizard::confirm(&format!("删除配置 '{name}'？"), false)? {
        return Ok(());
    }
    store.profiles.remove(name);
    store.save()?;
    println!("已删除 '{name}'");
    Ok(())
}

//! Interactive prompts (built on `inquire`).

use std::fs;

use anyhow::Result;
use inquire::autocompletion::{Autocomplete, Replacement};
use inquire::validator::Validation;
use inquire::{Confirm, CustomUserError, Select, Text};

use crate::profile::{Profile, Store};
use crate::validate;

/// What the user picked on the start screen.
pub enum Choice {
    Existing(String),
    New,
}

const NEW_LABEL: &str = "＋ 新建配置";

pub fn choose_profile(store: &Store) -> Result<Choice> {
    let width = store.profiles.keys().map(|k| k.len()).max().unwrap_or(0);
    let mut labels: Vec<String> = store
        .profiles
        .iter()
        .map(|(name, p)| {
            let desc = p
                .served_model_name
                .as_deref()
                .or(p.model.as_deref())
                .unwrap_or("");
            format!("{name:<width$}  {desc}")
        })
        .collect();
    labels.push(NEW_LABEL.to_string());
    let picked = Select::new("选择配置", labels.clone())
        .with_help_message("↑↓ 选择，回车确认，输入文字可过滤")
        .prompt()?;
    let idx = labels.iter().position(|l| *l == picked).unwrap_or(0);
    Ok(match store.profiles.keys().nth(idx) {
        Some(name) => Choice::Existing(name.clone()),
        None => Choice::New,
    })
}

/// Asks for every field; `prev` supplies defaults.
pub fn ask_profile(prev: &Profile) -> Result<Profile> {
    let model_dir = path_prompt("模型目录", prev.model_dir.as_deref(), PathKind::Dir, true)?
        .expect("required prompt returns a value");
    let draft_model = path_prompt(
        "Draft 模型目录（留空跳过）",
        prev.draft_model.as_deref(),
        PathKind::Dir,
        false,
    )?;

    // Default to the previous projector, else one found next to the model.
    let detected_mmproj = prev
        .mmproj
        .clone()
        .or_else(|| validate::find_mmproj(&model_dir));
    let mmproj = path_prompt(
        "视觉投影器 mmproj 文件（--mmproj，留空跳过）",
        detected_mmproj.as_deref(),
        PathKind::GgufFile,
        false,
    )?;

    // --language-only conflicts with --mmproj, so only ask without a projector.
    let language_only = mmproj.is_none()
        && Confirm::new("仅文本模式（--language-only，不加载视觉）？")
            .with_default(prev.language_only)
            .prompt()?;

    let offline = Confirm::new("是否离线？")
        .with_default(prev.offline || prev.model.is_none())
        .prompt()?;

    let persistent_cache = Confirm::new("持久化缓存（--persistent-cache，重启后保留 SSD 缓存）？")
        .with_default(prev.persistent_cache)
        .prompt()?;

    let max_memory = optional_text(
        "最大内存（如 16G，留空 = auto）",
        prev.max_memory.as_deref(),
        validate::memory,
    )?;

    let base = validate::dir_basename(&model_dir);
    let default_name = prev
        .served_model_name
        .clone()
        .unwrap_or_else(|| base.to_lowercase());
    let served_model_name = optional_text(
        "模型名字（--served-model-name，留空不设置）",
        Some(default_name.as_str()).filter(|s| !s.is_empty()),
        validate::name,
    )?;

    let model = ask_model_id(prev.model.as_deref(), &model_dir)?;

    let port = optional_text(
        "端口（留空 = 默认 8000）",
        prev.port.map(|p| p.to_string()).as_deref(),
        |s| {
            s.trim()
                .parse::<u16>()
                .ok()
                .filter(|p| *p > 0)
                .map(|p| p.to_string())
                .ok_or_else(|| "端口需为 1-65535".to_string())
        },
    )?
    .map(|s| s.parse::<u16>().expect("validated"));

    let max_context = optional_text(
        "最大上下文（如 100K，留空 = auto）",
        prev.max_context.as_deref(),
        validate::context,
    )?;

    Ok(Profile {
        model: Some(model),
        model_dir: Some(model_dir),
        draft_model,
        mmproj,
        language_only,
        offline,
        persistent_cache,
        max_memory,
        max_context,
        port,
        served_model_name,
        extra_args: prev.extra_args.clone(),
    })
}

/// Asks for `--model`; the default is the previous value or `local/<dir name>`.
pub fn ask_model_id(prev: Option<&str>, model_dir: &str) -> Result<String> {
    let base = validate::dir_basename(model_dir);
    let fallback = if base.is_empty() {
        String::new()
    } else {
        format!("local/{base}")
    };
    let default = prev.map(str::to_string).unwrap_or(fallback);
    let mut prompt = Text::new("模型 ID（--model）：")
        .with_help_message("配合 --model-dir 时，这是 API 中报告的模型 ID")
        .with_validator(|s: &str| -> Result<Validation, CustomUserError> {
            Ok(if s.trim().is_empty() {
                Validation::Invalid("不能为空".into())
            } else {
                Validation::Valid
            })
        });
    if !default.is_empty() {
        prompt = prompt.with_default(&default);
    }
    Ok(prompt.prompt()?.trim().to_string())
}

pub fn ask_save_name(store: &Store) -> Result<Option<String>> {
    loop {
        let name = optional_text("保存为配置？输入名称（留空不保存）", None, validate::name)?;
        let Some(name) = name else { return Ok(None) };
        if !store.profiles.contains_key(&name) || confirm_overwrite(&name)? {
            return Ok(Some(name));
        }
    }
}

pub fn confirm_overwrite(name: &str) -> Result<bool> {
    Ok(Confirm::new(&format!("配置 '{name}' 已存在，覆盖？"))
        .with_default(false)
        .prompt()?)
}

pub fn confirm(msg: &str, default: bool) -> Result<bool> {
    Ok(Confirm::new(msg).with_default(default).prompt()?)
}

/// Text prompt where an empty answer means "not set"; `check` validates and
/// normalizes non-empty input.
fn optional_text(
    message: &str,
    default: Option<&str>,
    check: fn(&str) -> std::result::Result<String, String>,
) -> Result<Option<String>> {
    let message = format!("{message}：");
    let mut prompt = Text::new(&message).with_validator(move |s: &str| {
        Ok(if s.trim().is_empty() {
            Validation::Valid
        } else {
            match check(s) {
                Ok(_) => Validation::Valid,
                Err(e) => Validation::Invalid(e.into()),
            }
        })
    });
    // Pre-filled rather than a default, so clearing the input really means "not set".
    if let Some(d) = default {
        prompt = prompt.with_initial_value(d);
    }
    let answer = prompt.prompt()?;
    if answer.trim().is_empty() {
        return Ok(None);
    }
    Ok(Some(check(&answer).expect("validated")))
}

/// What a path prompt accepts.
#[derive(Clone, Copy, PartialEq, Eq)]
enum PathKind {
    Dir,
    /// A file; completion offers directories and `*.gguf` files.
    GgufFile,
}

impl PathKind {
    fn check(self, input: &str) -> std::result::Result<String, String> {
        match self {
            PathKind::Dir => validate::existing_dir(input),
            PathKind::GgufFile => validate::existing_file(input),
        }
    }
}

/// Path prompt with Tab completion; returns the absolute, `~`-expanded path.
fn path_prompt(
    message: &str,
    default: Option<&str>,
    kind: PathKind,
    required: bool,
) -> Result<Option<String>> {
    let message = format!("{message}：");
    let mut prompt = Text::new(&message)
        .with_autocomplete(PathCompleter { kind })
        .with_help_message("Tab 补全路径，支持 ~")
        .with_validator(move |s: &str| {
            Ok(if s.trim().is_empty() {
                if required {
                    Validation::Invalid("不能为空".into())
                } else {
                    Validation::Valid
                }
            } else {
                match kind.check(s) {
                    Ok(_) => Validation::Valid,
                    Err(e) => Validation::Invalid(e.into()),
                }
            })
        });
    // Optional paths are pre-filled so they can be cleared to skip them.
    if let Some(d) = default {
        prompt = if required {
            prompt.with_default(d)
        } else {
            prompt.with_initial_value(d)
        };
    }
    let answer = prompt.prompt()?;
    if answer.trim().is_empty() {
        return Ok(None);
    }
    Ok(Some(kind.check(&answer).expect("validated")))
}

/// Completes paths, keeping the user's `~` prefix. Directories get a trailing
/// `/`; in `GgufFile` mode `*.gguf` files are offered too.
#[derive(Clone)]
struct PathCompleter {
    kind: PathKind,
}

impl PathCompleter {
    fn candidates(&self, input: &str) -> Vec<String> {
        let (dir_part, prefix) = match input.rfind('/') {
            Some(i) => (&input[..=i], &input[i + 1..]),
            None => ("", input),
        };
        let lookup = if dir_part.is_empty() {
            validate::expand_path(".")
        } else {
            validate::expand_path(dir_part)
        };
        let Ok(entries) = fs::read_dir(&lookup) else {
            return Vec::new();
        };
        let mut out: Vec<String> = entries
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().into_string().ok()?;
                if !name.starts_with(prefix) || (name.starts_with('.') && !prefix.starts_with('.'))
                {
                    return None;
                }
                let path = e.path();
                if path.is_dir() {
                    Some(format!("{dir_part}{name}/"))
                } else if self.kind == PathKind::GgufFile && name.to_lowercase().ends_with(".gguf")
                {
                    Some(format!("{dir_part}{name}"))
                } else {
                    None
                }
            })
            .collect();
        out.sort();
        out.truncate(20);
        out
    }
}

impl Autocomplete for PathCompleter {
    fn get_suggestions(&mut self, input: &str) -> Result<Vec<String>, CustomUserError> {
        if input.is_empty() {
            return Ok(Vec::new());
        }
        Ok(self.candidates(input))
    }

    fn get_completion(
        &mut self,
        input: &str,
        highlighted: Option<String>,
    ) -> Result<Replacement, CustomUserError> {
        if highlighted.is_some() {
            return Ok(highlighted);
        }
        let cands = self.candidates(input);
        let Some(first) = cands.first() else {
            return Ok(None);
        };
        let common = cands.iter().skip(1).fold(first.clone(), |acc, c| {
            acc.chars()
                .zip(c.chars())
                .take_while(|(a, b)| a == b)
                .map(|(a, _)| a)
                .collect()
        });
        Ok((common.len() > input.len()).then_some(common))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn completes_directories_only() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("models-a")).unwrap();
        fs::create_dir(dir.path().join("models-b")).unwrap();
        fs::create_dir(dir.path().join(".hidden")).unwrap();
        fs::write(dir.path().join("models-file"), "").unwrap();
        let base = format!("{}/", dir.path().display());

        let dirs = PathCompleter {
            kind: PathKind::Dir,
        };
        let got = dirs.candidates(&format!("{base}mod"));
        assert_eq!(
            got,
            [format!("{base}models-a/"), format!("{base}models-b/")]
        );

        let mut c = dirs.clone();
        let completion = c.get_completion(&format!("{base}mo"), None).unwrap();
        assert_eq!(completion, Some(format!("{base}models-")));

        assert!(
            dirs.candidates(&base)
                .iter()
                .all(|p| !p.contains(".hidden"))
        );
    }

    #[test]
    fn completes_gguf_files_for_mmproj() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("mm-dir")).unwrap();
        fs::write(dir.path().join("mmproj-F16.gguf"), "").unwrap();
        fs::write(dir.path().join("mm-notes.txt"), "").unwrap();
        let base = format!("{}/", dir.path().display());
        let files = PathCompleter {
            kind: PathKind::GgufFile,
        };
        assert_eq!(
            files.candidates(&format!("{base}mm")),
            [format!("{base}mm-dir/"), format!("{base}mmproj-F16.gguf")]
        );
    }
}

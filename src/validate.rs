//! Input validation and path helpers shared by the CLI and the wizard.

use std::path::{Path, PathBuf};

/// Expands a leading `~`, makes the path absolute and drops trailing `/` and
/// `.` components (so a Tab-completed `dir/` is stored as `dir`).
pub fn expand_path(input: &str) -> PathBuf {
    let input = input.trim();
    let expanded = match input.strip_prefix('~') {
        Some(rest) if rest.is_empty() || rest.starts_with('/') => match dirs::home_dir() {
            Some(home) => home.join(rest.trim_start_matches('/')),
            None => PathBuf::from(input),
        },
        _ => PathBuf::from(input),
    };
    let absolute = std::path::absolute(&expanded).unwrap_or(expanded);
    absolute.components().collect()
}

/// Expands the path and checks that it is an existing directory.
pub fn existing_dir(input: &str) -> Result<String, String> {
    let path = expand_path(input);
    if path.is_dir() {
        Ok(path.to_string_lossy().into_owned())
    } else {
        Err(format!("目录不存在: {}", path.display()))
    }
}

/// Expands the path and checks that it is an existing file.
pub fn existing_file(input: &str) -> Result<String, String> {
    let path = expand_path(input);
    if path.is_file() {
        Ok(path.to_string_lossy().into_owned())
    } else {
        Err(format!("文件不存在: {}", path.display()))
    }
}

/// Finds a vision projector (`mmproj*.gguf`, case-insensitive) in the model
/// directory; the first match by name when there are several.
pub fn find_mmproj(model_dir: &str) -> Option<String> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(model_dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file())
        .filter(|p| {
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            name.starts_with("mmproj") && name.ends_with(".gguf")
        })
        .collect();
    found.sort();
    found
        .into_iter()
        .next()
        .map(|p| p.to_string_lossy().into_owned())
}

fn split_number(s: &str) -> (&str, &str) {
    let idx = s
        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
        .unwrap_or(s.len());
    s.split_at(idx)
}

/// `16G`, `512M`, `1.5T`, … → normalized to upper case.
pub fn memory(s: &str) -> Result<String, String> {
    let s = s.trim().to_ascii_uppercase();
    let (num, unit) = split_number(&s);
    let num_ok = !num.is_empty()
        && !num.starts_with('.')
        && !num.ends_with('.')
        && num.matches('.').count() <= 1;
    if num_ok && matches!(unit, "K" | "M" | "G" | "T") {
        Ok(s)
    } else {
        Err(format!("内存格式错误: '{s}'，应如 16G、512M"))
    }
}

/// `32768`, `100K`, `1M` → normalized to upper case.
pub fn context(s: &str) -> Result<String, String> {
    let s = s.trim().to_ascii_uppercase();
    let (num, unit) = split_number(&s);
    if !num.is_empty() && !num.contains('.') && matches!(unit, "" | "K" | "M") {
        Ok(s)
    } else {
        Err(format!("上下文格式错误: '{s}'，应如 32K、100K、1M"))
    }
}

/// Profile names and served model names: letters, digits, `_`, `.`, `-`.
pub fn name(s: &str) -> Result<String, String> {
    let s = s.trim();
    if !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'))
    {
        Ok(s.to_string())
    } else {
        Err(format!("名称 '{s}' 无效：只能包含字母、数字、_ . -"))
    }
}

/// Last path component, used to derive defaults from the model directory.
pub fn dir_basename(path: &str) -> String {
    Path::new(path.trim_end_matches('/'))
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_formats() {
        assert_eq!(memory("16g").unwrap(), "16G");
        assert_eq!(memory("1.5T").unwrap(), "1.5T");
        assert!(memory("512M").is_ok());
        for bad in ["16", "G", "16GB", "1..5G", ".5G", "5.G", "abc"] {
            assert!(memory(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn context_formats() {
        assert_eq!(context("100k").unwrap(), "100K");
        assert!(context("32768").is_ok());
        assert!(context("1M").is_ok());
        for bad in ["", "K", "1.5K", "10G"] {
            assert!(context(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn names() {
        assert!(name("model-1").is_ok());
        assert!(name("inkling-2-mini.gguf_x").is_ok());
        assert!(name("bad name").is_err());
        assert!(name("").is_err());
        assert!(name("中文").is_err());
    }

    #[test]
    fn tilde_expansion() {
        let home = dirs::home_dir().unwrap();
        assert_eq!(expand_path("~"), home);
        assert_eq!(expand_path("~/a/b"), home.join("a/b"));
        assert_eq!(expand_path("/x/~y"), PathBuf::from("/x/~y"));
        assert_eq!(expand_path("/x/y/"), PathBuf::from("/x/y"));
        assert_eq!(expand_path("/x/./y"), PathBuf::from("/x/y"));
        assert_eq!(expand_path("/"), PathBuf::from("/"));
    }

    #[test]
    fn finds_mmproj_in_model_dir() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path().to_str().unwrap();
        assert_eq!(find_mmproj(d), None);
        std::fs::write(dir.path().join("model-Q4.gguf"), "").unwrap();
        std::fs::write(dir.path().join("mmproj-notes.txt"), "").unwrap();
        assert_eq!(find_mmproj(d), None);
        std::fs::write(dir.path().join("mmproj-F16.gguf"), "").unwrap();
        std::fs::write(dir.path().join("MMPROJ-BF16.GGUF"), "").unwrap();
        assert_eq!(
            find_mmproj(d),
            Some(dir.path().join("MMPROJ-BF16.GGUF").to_string_lossy().into())
        );
        assert_eq!(find_mmproj("/definitely/not/here"), None);
    }

    #[test]
    fn existing_file_rejects_dirs() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("a.gguf");
        std::fs::write(&f, "").unwrap();
        assert!(existing_file(f.to_str().unwrap()).is_ok());
        assert!(existing_file(dir.path().to_str().unwrap()).is_err());
    }

    #[test]
    fn basename() {
        assert_eq!(
            dir_basename("/a/Inkling-2-Mini-GGUF/"),
            "Inkling-2-Mini-GGUF"
        );
        assert_eq!(dir_basename("/a/b"), "b");
    }
}

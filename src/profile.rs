//! Saved launch profiles, stored as JSON at `~/.config/ripple/profiles.json`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

/// One saved set of `splash serve` options.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Profile {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_dir: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub draft_model: Option<String>,
    /// Local GGUF vision projector (`--mmproj`); needs `model_dir`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mmproj: Option<String>,
    /// Skip vision loading (`--language-only`); conflicts with `mmproj`.
    #[serde(default, skip_serializing_if = "is_false")]
    pub language_only: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub offline: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_memory: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_context: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub port: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub served_model_name: Option<String>,
    /// Keep the SSD cache across restarts (`--persistent-cache`).
    #[serde(default, skip_serializing_if = "is_false")]
    pub persistent_cache: bool,
    /// Extra arguments passed verbatim to `splash serve`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extra_args: Vec<String>,
}

fn is_false(b: &bool) -> bool {
    !*b
}

impl Profile {
    /// Human-readable `(key, value)` pairs of the fields that are set.
    pub fn fields(&self) -> Vec<(&'static str, String)> {
        let mut out = Vec::new();
        let mut push = |k: &'static str, v: &Option<String>| {
            if let Some(v) = v {
                out.push((k, v.clone()));
            }
        };
        push("model", &self.model);
        push("model_dir", &self.model_dir);
        push("draft_model", &self.draft_model);
        push("mmproj", &self.mmproj);
        push("max_memory", &self.max_memory);
        push("max_context", &self.max_context);
        push("served_model_name", &self.served_model_name);
        for (k, on) in [
            ("offline", self.offline),
            ("language_only", self.language_only),
            ("persistent_cache", self.persistent_cache),
        ] {
            if on {
                out.push((k, "true".into()));
            }
        }
        if let Some(p) = self.port {
            out.push(("port", p.to_string()));
        }
        if !self.extra_args.is_empty() {
            out.push(("extra_args", self.extra_args.join(" ")));
        }
        out
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Store {
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default)]
    pub profiles: BTreeMap<String, Profile>,
}

fn default_version() -> u32 {
    1
}

impl Default for Store {
    fn default() -> Self {
        Self {
            version: default_version(),
            profiles: BTreeMap::new(),
        }
    }
}

impl Store {
    /// Config file location: `$RIPPLE_CONFIG`, else `$XDG_CONFIG_HOME/ripple/profiles.json`,
    /// else `~/.config/ripple/profiles.json`.
    pub fn path() -> Result<PathBuf> {
        if let Some(p) = std::env::var_os("RIPPLE_CONFIG").filter(|p| !p.is_empty()) {
            return Ok(PathBuf::from(p));
        }
        let base = match std::env::var_os("XDG_CONFIG_HOME").filter(|p| !p.is_empty()) {
            Some(p) => PathBuf::from(p),
            None => dirs::home_dir()
                .context("cannot determine home directory")?
                .join(".config"),
        };
        Ok(base.join("ripple").join("profiles.json"))
    }

    pub fn load() -> Result<Self> {
        Self::load_from(&Self::path()?)
    }

    pub fn load_from(path: &Path) -> Result<Self> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let text = fs::read_to_string(path)
            .with_context(|| format!("读取配置失败: {}", path.display()))?;
        serde_json::from_str(&text).with_context(|| format!("配置文件损坏: {}", path.display()))
    }

    pub fn save(&self) -> Result<PathBuf> {
        let path = Self::path()?;
        self.save_to(&path)?;
        Ok(path)
    }

    /// Writes atomically: a temp file in the same directory, then rename.
    pub fn save_to(&self, path: &Path) -> Result<()> {
        let dir = path
            .parent()
            .filter(|d| !d.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        fs::create_dir_all(dir).with_context(|| format!("无法创建目录: {}", dir.display()))?;
        let mut text = serde_json::to_string_pretty(self)?;
        text.push('\n');
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, text).with_context(|| format!("写入失败: {}", tmp.display()))?;
        fs::rename(&tmp, path).with_context(|| format!("写入失败: {}", path.display()))?;
        Ok(())
    }

    pub fn get(&self, name: &str) -> Result<&Profile> {
        match self.profiles.get(name) {
            Some(p) => Ok(p),
            None => bail!("没有名为 '{name}' 的配置，可用 `ripple list` 查看"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_python_prototype_format() {
        let json = r#"{
          "version": 1,
          "profiles": {
            "model-1": {
              "model": "unsloth/Inkling-2-Mini-GGUF",
              "model_dir": "/m",
              "offline": true,
              "max_memory": "16G",
              "port": 9000,
              "served_model_name": "inkling"
            }
          }
        }"#;
        let store: Store = serde_json::from_str(json).unwrap();
        let p = &store.profiles["model-1"];
        assert!(p.offline);
        assert_eq!(p.port, Some(9000));
        assert_eq!(p.draft_model, None);
        assert!(p.extra_args.is_empty());
    }

    #[test]
    fn round_trip_omits_unset_fields() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sub/profiles.json");
        let mut store = Store::default();
        store.profiles.insert(
            "a".into(),
            Profile {
                model: Some("x/y".into()),
                ..Default::default()
            },
        );
        store.save_to(&path).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(!text.contains("offline"));
        assert!(!text.contains("extra_args"));
        assert_eq!(
            Store::load_from(&path).unwrap().profiles["a"],
            store.profiles["a"]
        );
    }

    #[test]
    fn missing_file_is_empty_store() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::load_from(&dir.path().join("nope.json")).unwrap();
        assert!(store.profiles.is_empty());
    }
}

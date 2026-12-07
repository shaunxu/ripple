//! End-to-end tests of the `ripple` binary. Each test uses its own config file
//! (via `RIPPLE_CONFIG`) and a fake splash executable, so nothing on the
//! machine is touched.

use std::fs;
use std::path::{Path, PathBuf};

use assert_cmd::Command;
use predicates::prelude::*;
use tempfile::TempDir;

struct Env {
    dir: TempDir,
}

impl Env {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("model")).unwrap();
        fs::create_dir(dir.path().join("draft")).unwrap();
        fs::write(dir.path().join("model/mmproj-F16.gguf"), "").unwrap();
        // A stand-in splash that echoes its arguments and exits with 7.
        let fake = dir.path().join("fake-splash");
        fs::write(&fake, "#!/bin/sh\necho \"FAKE $*\"\nexit 7\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&fake, fs::Permissions::from_mode(0o755)).unwrap();
        }
        Self { dir }
    }

    fn path(&self, p: &str) -> PathBuf {
        self.dir.path().join(p)
    }

    fn config(&self) -> PathBuf {
        self.path("cfg/profiles.json")
    }

    fn cmd(&self) -> Command {
        let mut c = Command::cargo_bin("ripple").unwrap();
        c.env("RIPPLE_CONFIG", self.config())
            .env("RIPPLE_SPLASH_BIN", self.path("fake-splash"));
        c
    }

    fn save_model_1(&self) {
        self.cmd()
            .args([
                "serve",
                "--model",
                "unsloth/Inkling-2-Mini-GGUF",
                "--model-dir",
            ])
            .arg(self.path("model"))
            .arg("--draft-model")
            .arg(self.path("draft"))
            .args(["--offline", "--max-memory", "16g", "--name", "inkling"])
            .args(["--save", "model-1", "--dry-run"])
            .assert()
            .success()
            .stdout(predicate::str::contains("已保存配置 'model-1'"));
    }
}

fn read_json(p: &Path) -> serde_json::Value {
    serde_json::from_str(&fs::read_to_string(p).unwrap()).unwrap()
}

#[test]
fn save_writes_profile_and_prints_command() {
    let env = Env::new();
    env.save_model_1();
    let json = read_json(&env.config());
    let p = &json["profiles"]["model-1"];
    assert_eq!(p["model"], "unsloth/Inkling-2-Mini-GGUF");
    assert_eq!(p["max_memory"], "16G");
    assert_eq!(p["offline"], true);
    assert_eq!(p["served_model_name"], "inkling");
}

#[test]
fn load_with_override_and_passthrough() {
    let env = Env::new();
    env.save_model_1();
    env.cmd()
        .args([
            "serve",
            "--load",
            "model-1",
            "--max-memory",
            "24G",
            "--online",
        ])
        .args(["--dry-run", "--", "--port", "9000"])
        .assert()
        .success()
        .stdout(predicate::str::contains("--max-memory 24G"))
        .stdout(predicate::str::contains("--offline").not())
        .stdout(predicate::str::contains(
            "--announce-served-name \\\n  --port 9000",
        ));
    // Overrides are not written back.
    assert_eq!(
        read_json(&env.config())["profiles"]["model-1"]["max_memory"],
        "16G"
    );
}

#[test]
fn load_unknown_profile_fails() {
    let env = Env::new();
    env.cmd()
        .args(["serve", "--load", "nope"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("没有名为 'nope' 的配置"));
}

#[test]
fn missing_splash_fails_before_doing_anything() {
    let env = Env::new();
    env.save_model_1();
    let missing = env.path("no-such-splash");
    // Fails even for an unknown profile or a would-be save: the check comes first.
    env.cmd()
        .env("RIPPLE_SPLASH_BIN", &missing)
        .args(["serve", "--load", "nope"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("未找到 splash 命令"));
    env.cmd()
        .env("RIPPLE_SPLASH_BIN", &missing)
        .args(["serve", "--model", "a/b", "--save", "other"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("未找到 splash 命令"));
    assert!(read_json(&env.config())["profiles"].get("other").is_none());
    // Interactive mode is never entered either.
    env.cmd()
        .env("RIPPLE_SPLASH_BIN", &missing)
        .arg("serve")
        .assert()
        .failure()
        .stderr(predicate::str::contains("未找到 splash 命令"));
}

#[test]
fn splash_is_looked_up_in_path() {
    let env = Env::new();
    env.save_model_1();
    let bin_dir = env.path("bin");
    fs::create_dir(&bin_dir).unwrap();
    fs::copy(env.path("fake-splash"), bin_dir.join("splash")).unwrap();
    env.cmd()
        .env_remove("RIPPLE_SPLASH_BIN")
        .env("PATH", &bin_dir)
        .args(["serve", "--load", "model-1"])
        .assert()
        .code(7)
        .stdout(predicate::str::contains("FAKE serve"));
    env.cmd()
        .env_remove("RIPPLE_SPLASH_BIN")
        .env("PATH", env.path("model"))
        .args(["serve", "--load", "model-1"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("未找到 splash 命令（splash）"));
}

#[test]
fn dry_run_and_list_work_without_splash() {
    let env = Env::new();
    env.save_model_1();
    let missing = env.path("no-such-splash");
    env.cmd()
        .env("RIPPLE_SPLASH_BIN", &missing)
        .args(["serve", "--load", "model-1", "--dry-run"])
        .assert()
        .success();
    env.cmd()
        .env("RIPPLE_SPLASH_BIN", &missing)
        .arg("list")
        .assert()
        .success();
}

#[test]
fn vision_and_cache_flags() {
    let env = Env::new();
    let mmproj = env.path("model/mmproj-F16.gguf");
    env.cmd()
        .args(["serve", "--model", "a/b", "--model-dir"])
        .arg(env.path("model"))
        .arg("--mmproj")
        .arg(&mmproj)
        .args(["--persistent-cache", "--save", "vision", "--dry-run"])
        .assert()
        .success()
        .stdout(predicate::str::contains(format!(
            "--mmproj {}",
            mmproj.display()
        )))
        .stdout(predicate::str::contains("--persistent-cache"));
    let saved = &read_json(&env.config())["profiles"]["vision"];
    assert_eq!(saved["mmproj"], mmproj.to_str().unwrap());
    assert_eq!(saved["persistent_cache"], true);

    // --language-only on the command line drops the saved projector.
    env.cmd()
        .args(["serve", "--load", "vision", "--language-only"])
        .args(["--no-persistent-cache", "--dry-run"])
        .assert()
        .success()
        .stdout(predicate::str::contains("--language-only"))
        .stdout(predicate::str::contains("--mmproj").not())
        .stdout(predicate::str::contains("--persistent-cache").not());
}

#[test]
fn vision_flag_errors() {
    let env = Env::new();
    // Both on the command line.
    env.cmd()
        .args([
            "serve",
            "--model",
            "a/b",
            "--language-only",
            "--mmproj",
            "x",
        ])
        .assert()
        .failure();
    // Projector without a model directory.
    env.cmd()
        .args(["serve", "--model", "a/b", "--mmproj"])
        .arg(env.path("model/mmproj-F16.gguf"))
        .arg("--dry-run")
        .assert()
        .failure()
        .stderr(predicate::str::contains("需要同时指定模型目录"));
    // Projector that is not a file.
    env.cmd()
        .args(["serve", "--model", "a/b", "--model-dir"])
        .arg(env.path("model"))
        .arg("--mmproj")
        .arg(env.path("draft"))
        .arg("--dry-run")
        .assert()
        .failure()
        .stderr(predicate::str::contains("文件不存在"));
}

#[test]
fn exec_replaces_process_with_splash() {
    let env = Env::new();
    env.save_model_1();
    env.cmd()
        .args(["serve", "--load", "model-1"])
        .assert()
        .code(7)
        .stdout(predicate::str::contains(
            "FAKE serve --model unsloth/Inkling-2-Mini-GGUF",
        ));
}

#[test]
fn rejects_bad_input() {
    let env = Env::new();
    env.cmd()
        .args([
            "serve",
            "--model",
            "a/b",
            "--max-memory",
            "16GB",
            "--dry-run",
        ])
        .assert()
        .failure()
        .stderr(predicate::str::contains("内存格式错误"));
    env.cmd()
        .args([
            "serve",
            "--model",
            "a/b",
            "--model-dir",
            "/definitely/not/here",
        ])
        .assert()
        .failure()
        .stderr(predicate::str::contains("目录不存在"));
    env.cmd()
        .args(["serve", "--offline", "--online", "--model", "a/b"])
        .assert()
        .failure();
}

#[test]
fn non_interactive_requires_model() {
    let env = Env::new();
    env.cmd()
        .args(["serve"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("非交互环境"));
    env.cmd()
        .args(["serve", "--model-dir"])
        .arg(env.path("model"))
        .assert()
        .failure()
        .stderr(predicate::str::contains("缺少 --model"));
}

#[test]
fn list_and_remove() {
    let env = Env::new();
    env.cmd()
        .arg("list")
        .assert()
        .success()
        .stdout(predicate::str::contains("还没有保存的配置"));
    env.save_model_1();
    env.cmd()
        .arg("ls")
        .assert()
        .success()
        .stdout(predicate::str::contains("■ model-1"))
        .stdout(predicate::str::contains("max_memory         16G"));
    env.cmd().args(["rm", "model-1", "-y"]).assert().success();
    assert!(
        read_json(&env.config())["profiles"]
            .as_object()
            .unwrap()
            .is_empty()
    );
    env.cmd().args(["rm", "model-1", "-y"]).assert().failure();
}

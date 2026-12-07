#!/usr/bin/env bash
# 发版入口：
#   ./scripts/release.sh                 # 按 Conventional Commits 自动计算 Semver 并发版
#   ./scripts/release.sh --version 0.4.0 # 手动指定版本号（首次发版必须指定）
#   ./scripts/release.sh --dry-run       # 只预览版本号/changelog/cargo-release 计划，零副作用
#   ./scripts/release.sh --yes           # 跳过推送前的确认
#
# 流程：
#   1. 本地（本脚本）：tools/release.py compute 解析版本号 -> cargo release 在 main 上
#      bump Cargo.toml/Cargo.lock、pre-release-hook 重写 CHANGELOG.md、提交
#      chore(release): vX.Y.Z（不打 tag）-> push main。
#   2. push 触发 .github/workflows/release-tag.yml：跑测试，通过后打 annotated tag
#      vX.Y.Z 并用 RELEASE_PAT 推送（GITHUB_TOKEN 推的 tag 不会触发其他 workflow）。
#   3. tag 推送触发 cargo-dist 的 release.yml：编译 aarch64-apple-darwin、建 GitHub
#      Release、更新 shaunxu/homebrew-tap 中的 Formula/ripple.rb。
#
# 前置：cargo install cargo-release cargo-dist。
# 一次性配置：仓库 Secrets 中的 RELEASE_PAT（本仓库 Contents 读写）与
# HOMEBREW_TAP_TOKEN（homebrew-tap 仓库 Contents 读写）。
set -euo pipefail
script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
repo_root="$(cd "$script_dir/.." && pwd)"

dry_run=false
assume_yes=false
version=""
while [[ $# -gt 0 ]]; do
  case "$1" in
    --dry-run)
      dry_run=true
      shift
      ;;
    -y|--yes)
      assume_yes=true
      shift
      ;;
    --version)
      version="${2:?--version requires a value, e.g. --version 0.4.0}"
      shift 2
      ;;
    --version=*)
      version="${1#--version=}"
      shift
      ;;
    -h|--help)
      sed -n '2,20p' "$0" | sed 's/^# \{0,1\}//'
      exit 0
      ;;
    *)
      echo "error: unknown argument: $1" >&2
      exit 2
      ;;
  esac
done

if ! cargo release --version >/dev/null 2>&1; then
  echo "error: cargo-release is not installed; run: cargo install cargo-release" >&2
  exit 1
fi

cd "$repo_root"

compute_args=()
if [[ -n "$version" ]]; then
  compute_args+=(--version "$version")
fi

# tools/release.py 负责版本号推断/校验，输出 JSON 供本脚本读取。
preview="$(python3 tools/release.py compute ${compute_args[@]+"${compute_args[@]}"})"
new_version="$(printf '%s' "$preview" | python3 -c 'import json,sys; print(json.load(sys.stdin)["version"])')"
tag="v${new_version}"

# 防护：Cargo.toml 版本领先最新 tag 时，说明 release 提交已推送但 tag 没打上
# （通常是 release-tag.yml 失败）。此时应补发缺失的 tag，而不是再发一版。
manifest_version="$(python3 -c '
import re, sys
match = re.search(r"^version\s*=\s*\"([^\"]+)\"", open(sys.argv[1]).read(), re.M)
print(match.group(1) if match else "")
' Cargo.toml)"
tag_version="$(printf '%s' "$preview" | python3 -c 'import json,sys; v=json.load(sys.stdin)["current_version"]; print(v or "")')"
if [[ -n "$tag_version" && "$manifest_version" != "$tag_version" ]]; then
  echo "error: Cargo.toml is already at ${manifest_version}, but tag v${manifest_version} does not exist" >&2
  echo "       (the release commit was pushed, but the tag push failed)." >&2
  echo "Publish the missing tag instead of releasing again:" >&2
  echo "  - Actions tab -> 'Release Tag' workflow -> Run workflow (recommended), or" >&2
  echo "  - git tag -a v${manifest_version} -m 'chore(release): v${manifest_version}'" >&2
  echo "    git push origin v${manifest_version}" >&2
  exit 1
fi

echo "Releasing ${tag}"
echo "----------------------------------------"
printf '%s\n' "$preview"

if [[ "$dry_run" == true ]]; then
  echo "----------------------------------------"
  echo "[dry-run] cargo-release plan (no changes will be made):"
  cargo release "$new_version" --no-push --no-tag --no-confirm
  exit 0
fi

current_branch="$(git rev-parse --abbrev-ref HEAD)"
if [[ "$current_branch" != "main" ]]; then
  echo "error: release must run from main (current branch: ${current_branch})" >&2
  exit 1
fi

if ! git diff --quiet || ! git diff --cached --quiet; then
  echo "error: working tree is not clean; commit or stash changes before releasing" >&2
  exit 1
fi

# main 必须与远端同步，否则 CHANGELOG 会漏提交，push 也会被拒。
git fetch origin main --tags
if [[ "$(git rev-parse main)" != "$(git rev-parse origin/main)" ]]; then
  echo "error: local main is out of sync with origin/main; run: git pull --ff-only (or push first)" >&2
  exit 1
fi

if git show-ref --verify --quiet "refs/tags/${tag}"; then
  echo "error: tag ${tag} already exists; nothing to release" >&2
  exit 1
fi

if [[ "$assume_yes" != true ]]; then
  read -r -p "Bump to ${new_version}, commit and push main to trigger the release? [y/N] " answer
  if [[ ! "$answer" =~ ^[Yy]$ ]]; then
    echo "aborted" >&2
    exit 1
  fi
fi

# 失败时把未推送的 release 提交撤掉，回到发版前的状态。
start_sha="$(git rev-parse HEAD)"
cleanup() {
  local rc=$?
  if [[ $rc -ne 0 ]] && [[ "$(git rev-parse origin/main)" == "$start_sha" ]]; then
    git reset --hard "$start_sha" >/dev/null
    echo "release failed; local main reset to ${start_sha:0:7}" >&2
  fi
  exit $rc
}
trap cleanup EXIT

cargo release "$new_version" --execute --no-confirm --no-tag --no-push

git push origin main

trap - EXIT
echo "----------------------------------------"
echo "Pushed release commit for ${tag}." >&2
echo "release-tag.yml will run the tests and push the tag; cargo-dist then builds" >&2
echo "and publishes. Follow along: gh run watch / https://github.com/shaunxu/ripple/actions" >&2

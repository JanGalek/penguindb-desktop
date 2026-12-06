#!/usr/bin/env bash
# Usage: scripts/release.sh 0.2.0
# Bumps the app versions, commits, tags v<version> and pushes (which starts the native release workflow).
set -euo pipefail
cd "$(dirname "$0")/.."

version="${1:-}"
if [[ ! "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
  echo "Usage: $0 <major.minor.patch>" >&2
  exit 1
fi
if [[ -n "$(git status --porcelain)" ]]; then
  echo "Commit or stash your changes first." >&2
  exit 1
fi
if git rev-parse -q --verify "refs/tags/v$version" >/dev/null; then
  echo "Tag v$version already exists." >&2
  exit 1
fi

npm version "$version" --no-git-tag-version >/dev/null
sed -i "0,/^version = \".*\"/s//version = \"$version\"/" src-tauri/Cargo.toml
sed -i "0,/\"version\": \".*\"/s//\"version\": \"$version\"/" src-tauri/tauri.conf.json
cargo check --manifest-path src-tauri/Cargo.toml --quiet --locked --no-default-features --features native-ui --bin penguindb-desktop-native

git add -A
git commit -m "Release $version" -m "Co-authored-by: Copilot <223556219+Copilot@users.noreply.github.com>"
git tag "v$version"
git push origin HEAD "v$version"
echo "Released v$version"

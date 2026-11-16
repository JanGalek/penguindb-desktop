#!/usr/bin/env bash
set -euo pipefail

root=$(git -C "$(dirname "$0")/.." rev-parse --show-toplevel)
ref=${1:-}
output=${2:-}
if [[ ! "$ref" =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ || -z "$output" ]]; then
  echo "Usage: $0 v<major.minor.patch> <existing-output-directory>" >&2
  exit 1
fi
version=${ref#v}
output=$(realpath -e -- "$output")
[[ -d "$output" ]] || { echo "Output must be an existing directory" >&2; exit 1; }
git -C "$root" rev-parse --verify "refs/tags/$ref^{commit}" >/dev/null

work=$(mktemp -d "${TMPDIR:-/tmp}/penguindb-copr.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
source_dir="$work/penguindb-$version"
mkdir -p "$source_dir" "$work/sources" "$work/srpms"
git -C "$root" archive "refs/tags/$ref" | tar -x -C "$source_dir"

cd "$source_dir"
node - "$version" <<'NODE'
const fs = require('fs');
const expected = process.argv[2];
const versions = [
  JSON.parse(fs.readFileSync('package.json')).version,
  JSON.parse(fs.readFileSync('package-lock.json')).version,
  JSON.parse(fs.readFileSync('src-tauri/tauri.conf.json')).version,
  fs.readFileSync('src-tauri/Cargo.toml', 'utf8').match(/^version = "([^"]+)"/m)?.[1],
];
if (versions.some(version => version !== expected)) {
  throw new Error(`Tag version ${expected} does not match package versions: ${versions.join(', ')}`);
}
NODE
test -f src-tauri/Cargo.lock || { echo "The tag must contain src-tauri/Cargo.lock" >&2; exit 1; }

echo "Preparing npm dependencies..."
npm ci --cache "$source_dir/.npm-cache" --no-audit --fund=false
echo "Vendoring locked Rust dependencies..."
mkdir -p src-tauri/.cargo
(cd src-tauri && cargo vendor --locked --versioned-dirs vendor > .cargo/config.toml)

tar -C "$work" --exclude="penguindb-$version/node_modules" \
  --exclude="penguindb-$version/.npm-cache/_logs" \
  --exclude="penguindb-$version/.npm-cache/_update-notifier-last-checked" \
  -czf "$work/sources/penguindb-$version.tar.gz" "penguindb-$version"
sed "s/@VERSION@/$version/g" packaging/penguindb.spec.in > "$work/penguindb.spec"
rpmbuild -bs --nodeps --define 'dist %{nil}' --define "_sourcedir $work/sources" \
  --define "_srcrpmdir $work/srpms" "$work/penguindb.spec"

srpm="$work/srpms/penguin-db-$version-1.src.rpm"
test -f "$srpm"
test ! -e "$output/$(basename "$srpm")" || { echo "Output already exists: $output/$(basename "$srpm")" >&2; exit 1; }
cp -- "$srpm" "$output/"
echo "Created $output/$(basename "$srpm")"

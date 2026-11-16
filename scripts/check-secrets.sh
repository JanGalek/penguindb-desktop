#!/usr/bin/env bash
set -euo pipefail

root=$(git -C "$(dirname "$0")/.." rev-parse --show-toplevel)
if [[ $(git -C "$root" rev-parse --is-shallow-repository) != false ]]; then
  echo "Secret scan requires a complete Git history, not a shallow clone." >&2
  exit 2
fi

umask 077
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT

cd "$root"
status=0
gitleaks git --log-opts='--branches --remotes --tags HEAD' --redact=100 --no-banner \
  --exit-code 42 --report-format json --report-path "$work/findings.json" "$root" \
  >"$work/scanner.log" 2>&1 || status=$?

case "$status" in
  0)
    echo "No potential secrets detected in the available branch and tag history."
    ;;
  42)
    python3 - "$work/findings.json" <<'PY'
import json
import sys

with open(sys.argv[1], encoding="utf-8") as report:
    findings = json.load(report)
print(f"Potential secrets detected: {len(findings)}. Review them locally; do not publish yet.")
for finding in findings:
    print(json.dumps({key: finding.get(key) for key in ("RuleID", "File", "StartLine", "Commit")}, ensure_ascii=True))
PY
    exit 1
    ;;
  *)
    echo "Secret scan failed (exit $status). Check Gitleaks and repository access; rerun Gitleaks locally with --redact=100 for diagnostics." >&2
    exit 2
    ;;
esac

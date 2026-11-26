#!/usr/bin/env sh
# PostToolUse hook: formats the Rust file Claude just edited, so CI's format check never fails.
# Silently does nothing without jq or rustfmt.
command -v jq >/dev/null && command -v rustfmt >/dev/null || exit 0
file=$(jq -r '.tool_input.file_path // empty')
case "$file" in
  *.rs) [ -f "$file" ] && rustfmt --edition 2024 "$file" ;;
esac
exit 0

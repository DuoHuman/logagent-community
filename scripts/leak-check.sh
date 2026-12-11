#!/usr/bin/env bash
# Leak guard: fails when the repository contains a denylisted term.
#
# The denylist names features, modules and identifiers that do not belong
# in LogAgent Community. Exceptions live in scripts/leak-allowlist.txt, each
# with a reason, in one of two forms:
#
#   <path> | <term> | <reason>     the term may appear in that one file
#   token  | <word> | <reason>     this exact word (e.g. the AW field name
#                                  `pulsetime`) is removed from every line
#                                  before the terms are matched
#
# Run from anywhere:  bash scripts/leak-check.sh
# Scans every file except target/, .git/, vendor/ (third-party code),
# images, this script and the allow-list itself.

set -u
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
ALLOW="$ROOT/scripts/leak-allowlist.txt"
cd "$ROOT" || exit 2

TERMS=(
  project_id task_id ai_ camera fatigue posture shield licens sync_ pulse
  attribution foreground_hook browser_title keystroke mouse_click
  duohuman invoice billing worklog ontology correlation insight
  flow_detector deep_work agent_wal
  docs/audit docs/design/5
  logagent-core logagent-tauri 'LogAgent\LogAgent' 'LogAgent/LogAgent'
)

mapfile -d '' FILES < <(find . \
  \( -path ./target -o -path ./.git -o -path ./vendor -o -name node_modules -o -path ./ui/dist -o -path '*/target' \) -prune -o \
  -type f ! -path ./scripts/leak-check.sh ! -path ./scripts/leak-allowlist.txt \
  ! -name '*.png' ! -name '*.ico' -print0)

trim() { sed 's/^[[:space:]]*//;s/[[:space:]]*$//'; }

# Parse the allow-list.
TOKENS=()
FILE_RULES=()
if [ -f "$ALLOW" ]; then
  while IFS='|' read -r p t r; do
    p="$(printf '%s' "$p" | trim)"; t="$(printf '%s' "$t" | trim)"; r="$(printf '%s' "${r:-}" | trim)"
    case "$p" in ''|\#*) continue ;; esac
    if [ -z "$t" ] || [ -z "$r" ]; then
      echo "leak-check: allow-list entry without term or reason: $p"
      exit 2
    fi
    if [ "$p" = "token" ]; then
      TOKENS+=("$t")
    else
      FILE_RULES+=("$p|$t")
    fi
  done < "$ALLOW"
fi
TOKEN_LIST="$(printf '%s\n' "${TOKENS[@]+"${TOKENS[@]}"}")"

file_allowed() {
  local key="$1|$2" rule
  key="${key,,}"
  for rule in "${FILE_RULES[@]+"${FILE_RULES[@]}"}"; do
    if [ "${rule,,}" = "$key" ]; then
      return 0
    fi
  done
  return 1
}

# True when the line still contains the term after removing allowed tokens.
still_hits() {
  awk -v term="$2" -v tokens="$TOKEN_LIST" 'BEGIN {
    line = tolower(ARGV[1]); ARGV[1] = ""
    n = split(tokens, tk, "\n")
    for (i = 1; i <= n; i++) {
      w = tolower(tk[i]); if (w == "") continue
      while ((pos = index(line, w)) > 0) line = substr(line, 1, pos - 1) " " substr(line, pos + length(w))
    }
    exit index(line, tolower(term)) > 0 ? 0 : 1
  }' "$1"
}

status=0
hits=0
for term in "${TERMS[@]}"; do
  # Literal, case-insensitive match. The term is escaped into a basic regex
  # because some grep builds crash on `-i -F`; grep exit 2+ is an error,
  # never a silent pass.
  pattern="$(printf '%s' "$term" | sed 's/[][\.*^$/]/\\&/g')"
  matches="$(grep -n -i -e "$pattern" -- "${FILES[@]}")"
  rc=$?
  if [ "$rc" -gt 1 ]; then
    echo "leak-check: grep failed (exit $rc) for term [$term]"
    exit 2
  fi
  while IFS= read -r line; do
    [ -z "$line" ] && continue
    file="${line%%:*}"; file="${file#./}"
    rest="${line#*:}"; content="${rest#*:}"
    file_allowed "$file" "$term" && continue
    still_hits "$content" "$term" || continue
    echo "LEAK [$term] $file:${rest%%:*}: $content"
    hits=$((hits + 1))
    status=1
  done <<< "$matches"
done

# Every file exception must still be needed.
for rule in "${FILE_RULES[@]+"${FILE_RULES[@]}"}"; do
  p="${rule%%|*}"; t="${rule#*|}"
  pattern="$(printf '%s' "$t" | sed 's/[][\.*^$/]/\\&/g')"
  if [ ! -f "$p" ] || ! grep -q -i -e "$pattern" -- "$p"; then
    echo "STALE allow-list entry: $p | $t"
    status=1
  fi
done

# The lock file must not name any package of another code base.
if grep -q -e 'name = "logagent-core"' -e 'name = "logagent-tauri"' Cargo.lock 2>/dev/null; then
  echo "LEAK Cargo.lock lists a package that is not part of this repository"
  status=1
fi

if [ "$status" -eq 0 ]; then
  echo "leak-check: OK (${#FILES[@]} files, ${#TERMS[@]} terms, ${#TOKENS[@]} tokens, ${#FILE_RULES[@]} file exceptions)"
else
  echo "leak-check: FAILED ($hits hit(s))"
fi
exit "$status"

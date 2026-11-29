#!/usr/bin/env bash
set -euo pipefail

DRY_RUN=0
DEBUG_ONLY=0
INCREMENTAL_ONLY=0
ALL=0
FORCE=0

usage() {
    cat <<'EOF'
Usage: clean-build.sh [OPTIONS]

Modes (mutually exclusive; default is --debug-only):
  --debug-only         Clean target/debug only (preserves target/release)
  --incremental-only   Clean target/debug/incremental and target/release/incremental
  --all                Clean target/, dist/, and .vite/

Options:
  --dry-run            Show what would be deleted and disk space freed without deleting
  --force              Skip [y/N] confirmation prompt
  -h, --help           Show this help message and exit
EOF
}

while [[ $# -gt 0 ]]; do
    case "$1" in
        --dry-run)
            DRY_RUN=1
            ;;
        --debug-only)
            DEBUG_ONLY=1
            ;;
        --incremental-only)
            INCREMENTAL_ONLY=1
            ;;
        --all)
            ALL=1
            ;;
        --force)
            FORCE=1
            ;;
        -h|--help)
            usage
            exit 0
            ;;
        *)
            echo "Error: Unknown argument '$1'. Run with --help for usage." >&2
            exit 1
            ;;
    esac
    shift
done

mode_count=$((DEBUG_ONLY + INCREMENTAL_ONLY + ALL))
if [[ "$mode_count" -gt 1 ]]; then
    echo "Error: Conflicting mode flags specified. Choose at most one of: --debug-only, --incremental-only, or --all." >&2
    exit 1
fi

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"

if [[ ! -f "$REPO_ROOT/Cargo.toml" || ! -f "$REPO_ROOT/src-tauri/tauri.conf.json" ]]; then
    echo "Error: Safety check failed: '$REPO_ROOT' does not contain both Cargo.toml and src-tauri/tauri.conf.json." >&2
    exit 1
fi

if [[ "$ALL" -eq 1 ]]; then
    MODE_NAME="All (target, dist, .vite)"
    TARGETS=("target" "dist" ".vite")
elif [[ "$INCREMENTAL_ONLY" -eq 1 ]]; then
    MODE_NAME="IncrementalOnly (target/debug/incremental, target/release/incremental)"
    TARGETS=("target/debug/incremental" "target/release/incremental")
else
    MODE_NAME="DebugOnly (target/debug)"
    TARGETS=("target/debug")
fi

is_allowed_target() {
    case "$1" in
        "target"|"target/debug"|"target/debug/incremental"|"target/release/incremental"|"dist"|".vite")
            return 0
            ;;
        *)
            return 1
            ;;
    esac
}

get_size_kb() {
    local path="$1"
    if [[ ! -e "$path" ]]; then
        echo 0
        return
    fi
    du -sk "$path" 2>/dev/null | awk 'NR==1 {print $1+0}'
}

format_kb() {
    local kb="$1"
    awk -v kb="$kb" 'BEGIN {
        if (kb >= 1048576) {
            printf "%.2f GB", kb / 1048576
        } else if (kb >= 1024) {
            printf "%.2f MB", kb / 1024
        } else {
            printf "%d KB", kb
        }
    }'
}

echo "Echo AI Build Cleanup"
echo "  Repo root : $REPO_ROOT"
echo "  Mode      : $MODE_NAME"
if [[ "$DRY_RUN" -eq 1 ]]; then
    echo "  Dry run   : Yes"
else
    echo "  Dry run   : No"
fi
echo ""
echo "Selected targets:"

total_before_kb=0
existing_targets=()

for rel in "${TARGETS[@]}"; do
    if ! is_allowed_target "$rel"; then
        echo "Error: Internal safety check failed: '$rel' is not in the allowlist." >&2
        exit 1
    fi

    full_path="$REPO_ROOT/$rel"
    case "$full_path" in
        "$REPO_ROOT"/*) ;;
        *)
            echo "Error: Safety check failed: '$full_path' is outside verified repository root '$REPO_ROOT'." >&2
            exit 1
            ;;
    esac

    if [[ -e "$full_path" ]]; then
        size_kb="$(get_size_kb "$full_path")"
        total_before_kb=$((total_before_kb + size_kb))
        existing_targets+=("$rel")
        printf "  [EXISTS]  %-32s %s\n" "$rel" "$(format_kb "$size_kb")"
    else
        printf "  [ABSENT]  %-32s 0 KB\n" "$rel"
    fi
done

echo ""
echo "Total size before cleanup: $(format_kb "$total_before_kb")"

if [[ "${#existing_targets[@]}" -eq 0 ]]; then
    echo "Nothing to clean. All selected build artifact directories are already absent."
    exit 0
fi

if [[ "$DRY_RUN" -eq 1 ]]; then
    echo ""
    echo "[DRY RUN] No files were deleted."
    echo "Summary:"
    echo "  Before : $(format_kb "$total_before_kb")"
    echo "  Freed  : 0 KB (would free $(format_kb "$total_before_kb"))"
    echo "  After  : $(format_kb "$total_before_kb")"
    exit 0
fi

if [[ "$FORCE" -ne 1 ]]; then
    printf "Proceed with deleting these build artifacts? [y/N] "
    read -r reply
    case "$reply" in
        [yY]|[yY][eE][sS]) ;;
        *)
            echo "Aborted. No files were deleted."
            exit 0
            ;;
    esac
fi

echo ""
for rel in "${existing_targets[@]}"; do
    echo "Removing $rel..."
    rm -rf "${REPO_ROOT:?}/$rel"
done

total_after_kb=0
for rel in "${existing_targets[@]}"; do
    full_path="$REPO_ROOT/$rel"
    if [[ -e "$full_path" ]]; then
        size_kb="$(get_size_kb "$full_path")"
        total_after_kb=$((total_after_kb + size_kb))
    fi
done

freed_kb=$((total_before_kb - total_after_kb))
if [[ "$freed_kb" -lt 0 ]]; then
    freed_kb=0
fi

echo ""
echo "Cleanup complete. Summary:"
echo "  Before : $(format_kb "$total_before_kb")"
echo "  Freed  : $(format_kb "$freed_kb")"
echo "  After  : $(format_kb "$total_after_kb")"
exit 0

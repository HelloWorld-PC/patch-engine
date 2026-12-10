#!/bin/sh
# Remove patch-engine from a Mac.
#
# Usage: sudo packaging/uninstall.sh [--dry-run] [--keep-state] [--keep-logs] [--keep-profile]
#
# --dry-run        print the commands without changing anything (no root needed)
# --keep-state     keep ~/Library/Application Support/patch-engine
# --keep-logs      keep ~/Library/Logs/patch-engine
# --keep-profile   keep /Library/Managed Preferences/com.helloworldpc.patch-engine.plist
set -eu

DRY_RUN=0
KEEP_STATE=0
KEEP_LOGS=0
KEEP_PROFILE=0

usage() {
  cat <<'USAGE'
Usage: sudo packaging/uninstall.sh [--dry-run] [--keep-state] [--keep-logs] [--keep-profile]

  --dry-run        print the commands without changing anything

  --keep-state     keep the user's state file and directory

  --keep-logs      keep the engine log directory

  --keep-profile   keep the managed profile plist
USAGE
}

for arg in "$@"; do
  case "$arg" in
    --dry-run) DRY_RUN=1 ;;
    --keep-state) KEEP_STATE=1 ;;
    --keep-logs) KEEP_LOGS=1 ;;
    --keep-profile) KEEP_PROFILE=1 ;;
    -h|--help) usage; exit 0 ;;
    *) echo "unknown option: $arg" >&2; usage >&2; exit 2 ;;
  esac
done

if [ "$DRY_RUN" -ne 1 ] && [ "$(id -u)" -ne 0 ]; then
  echo "run as root (sudo) or use --dry-run" >&2
  exit 1
fi

# Run a command, or print it in dry-run mode.
run() {
  if [ "$DRY_RUN" -eq 1 ]; then
    printf 'would: %s\n' "$*"
  else
    "$@"
  fi
}

# Run a command and ignore a failure (for a job that is not loaded).
try_run() {
  if [ "$DRY_RUN" -eq 1 ]; then
    printf 'would: %s\n' "$*"
  else
    "$@" >/dev/null 2>&1 || true
  fi
}

remove_path() {
  path=$1
  if [ -e "$path" ] || [ -L "$path" ]; then
    run rm -f "$path"
  fi
}

remove_dir() {
  path=$1
  if [ -d "$path" ]; then
    run rm -rf "$path"
  fi
}

# The console user owns the state and the logs.
console_user=$(stat -f%Su /dev/console 2>/dev/null || true)
console_uid=""
console_home=""
case "$console_user" in
  ""|root|loginwindow) ;;
  *)
    console_uid=$(id -u "$console_user" 2>/dev/null || true)
    console_home=$(dscl . -read "/Users/$console_user" NFSHomeDirectory 2>/dev/null \
      | awk '/^NFSHomeDirectory:/ {print $2}')
    ;;
esac

# Stop the per-user agent first.
if [ -n "$console_uid" ]; then
  try_run launchctl bootout "gui/$console_uid/com.helloworldpc.patch-engine.agent"
fi

# Stop and remove the helper daemon.
try_run launchctl bootout system/com.helloworldpc.patch-engine.helper
remove_path /Library/LaunchDaemons/com.helloworldpc.patch-engine.helper.plist
remove_path /Library/LaunchAgents/com.helloworldpc.patch-engine.agent.plist
remove_path /usr/local/libexec/patch-engine-helper
remove_path /usr/local/bin/patch-engine

# User data, unless kept.
if [ -n "$console_home" ]; then
  if [ "$KEEP_STATE" -ne 1 ]; then
    remove_dir "$console_home/Library/Application Support/patch-engine"
  fi
  if [ "$KEEP_LOGS" -ne 1 ]; then
    remove_dir "$console_home/Library/Logs/patch-engine"
  fi
fi

# The managed profile. Jamf may deliver it again unless it is scoped out.
if [ "$KEEP_PROFILE" -ne 1 ]; then
  remove_path /Library/Managed Preferences/com.helloworldpc.patch-engine.plist
fi

if [ "$DRY_RUN" -eq 1 ]; then
  echo "dry run complete; nothing changed"
else
  echo "patch-engine uninstalled"
fi

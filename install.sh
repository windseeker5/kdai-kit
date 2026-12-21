#!/usr/bin/env bash
# KDAI kit installer for Mac and Linux:
#   curl -fsSL https://raw.githubusercontent.com/windseeker5/kdai-kit/main/install.sh | bash
# It checks git, installs Bun (runs the kit), clones the kit to ~/.kdai-kit,
# then runs `kit setup`, which installs the tools (Homebrew asks for your password once). Safe to run again.
# Optional: KDAI_REPO (git address), KDAI_DIR (where to clone), KDAI_SETUP_ARGS (e.g. "--yes").

set -euo pipefail

REPO="${KDAI_REPO:-https://github.com/windseeker5/kdai-kit.git}"
DIR="${KDAI_DIR:-$HOME/.kdai-kit}"

step() { printf '\n\033[36m==> %s\033[0m\n' "$1"; }
ok() { printf '    \033[32mOK\033[0m  %s\n' "$1"; }
die() { printf '\033[31m%s\033[0m\n' "$1" >&2; exit 1; }

# A fresh Mac has a fake `git` that only opens Apple's installer: get the real tools first.
if [ "$(uname -s)" = Darwin ] && ! xcode-select -p >/dev/null 2>&1; then
  step 'Apple developer tools (for Git)'
  xcode-select --install >/dev/null 2>&1 || true
  printf '    A window opened: click "Install" and wait (5 to 15 minutes). This continues by itself.\n'
  until xcode-select -p >/dev/null 2>&1; do sleep 10; done
fi

step 'Git'
if ! command -v git >/dev/null 2>&1; then
  if [ "$(uname -s)" = Darwin ]; then
    die 'Git is missing. Run "xcode-select --install" (it asks for your Mac password), then run this installer again.'
  fi
  die 'Git is missing. Install it with your package manager (for example: sudo apt install git), then run this installer again.'
fi
ok "$(git --version)"

step 'Bun'
export PATH="$HOME/.bun/bin:$PATH"
if ! command -v bun >/dev/null 2>&1; then
  command -v curl >/dev/null 2>&1 || die 'curl is missing. Install it, then run this installer again.'
  curl -fsSL https://bun.sh/install | bash || die 'Bun could not be installed. Check your internet connection and run this installer again.'
fi
ok "bun $(bun --version)"

step 'The kit'
if [ -d "$DIR/.git" ]; then
  git -C "$DIR" pull --ff-only || die "Could not update $DIR. If you edited files in it, undo those edits and run this again."
else
  git clone "$REPO" "$DIR" || die "Could not download the kit from $REPO."
fi
(cd "$DIR" && bun install) || die 'bun install failed. Check your internet connection.'
ok "$DIR"

step 'Setup'
# Piped from curl, stdin is the script itself: give setup the keyboard back so it can ask questions.
if [ ! -t 0 ] && (: </dev/tty) 2>/dev/null; then exec </dev/tty; fi
# shellcheck disable=SC2086
exec bun "$DIR/src/cli.ts" setup ${KDAI_SETUP_ARGS:-}

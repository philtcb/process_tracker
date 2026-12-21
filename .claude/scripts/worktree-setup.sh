#!/bin/sh
# Run inside a worktree. Copies the main checkout's git-ignored local files (.env keys)
# and fetches dependencies, so cargo check, cargo test and swift build work there too.
set -e
here=$(git rev-parse --show-toplevel)
main=$(cd "$(git rev-parse --git-common-dir)/.." && pwd)
if [ "$here" = "$main" ]; then
  echo "Run this inside a worktree, not the main checkout."
  exit 1
fi
for f in .env .env.local; do
  if [ -f "$main/$f" ] && [ ! -e "$here/$f" ]; then cp "$main/$f" "$here/$f"; echo "copied $f"; fi
done
if [ -f "$here/Cargo.toml" ] && command -v cargo >/dev/null 2>&1; then
  (cd "$here" && cargo fetch) && echo "fetched Rust dependencies"
fi
echo "worktree ready: $here"

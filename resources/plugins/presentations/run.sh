#!/bin/sh
# GUI launches on macOS may not inherit the login shell's package search paths.
set -eu
if [ "$(uname)" = Darwin ]; then
  PATH="$PATH:/opt/homebrew/bin:/usr/local/bin:$HOME/.cargo/bin"
  export PATH
fi
script="$(dirname "$0")/deck.py"
for py in python3 /opt/homebrew/bin/python3 /usr/local/bin/python3; do
  if "$py" -c 'import sys, pptx; assert sys.version_info >= (3,10) and pptx.__version__ == "1.0.2"' 2>/dev/null; then
    exec "$py" "$script" "$@"
  fi
done
exec uv run --script "$script" "$@"

#!/usr/bin/env bash
#
# Load a file into a board's memory through U-Boot and the serial port, for a
# board with no network or a broken flash.
#
#   ./uboot-load.sh kernel.itb                        loads it, stays in U-Boot
#   ./uboot-load.sh kernel.itb 'bootm ${loadaddr}'    then runs a U-Boot command
#
# In that command, U-Boot's ${loadaddr} is where the file is, and ${filesize}
# its size. Keep the single quotes, or your shell replaces them.
#
# Before: start maxicom on the board, and set these in its config.toml:
#
#   [api]
#   enabled = true
#   device = "on"

# U-Boot's prompt: change it if your board has another one
prompt='=> '

if [ ! -f "$1" ]; then
  echo "Usage: $0 <file> [U-Boot command]" >&2
  exit 2
fi
file=$(realpath "$1")
size=$(wc -c < "$file")

# Stop at the first step that fails: maxicom says why
set -e

# 1. Get U-Boot's prompt: send Ctrl-C (\x03) every 100 ms until it shows, for a
#    minute at most. It stops the autoboot, and does no harm at the prompt
echo "Waiting for U-Boot: reset the board, unless it's at the prompt already"
maxicom cli -q mash '\x03' "$prompt" 100 60000
maxicom cli -q sleep 500

# 2. Start U-Boot's receiver, then send the file. maxicom shows the progress
echo "Loading $file ($size bytes)"
maxicom cli -q send 'loady\r'
maxicom cli -q upload ymodem "$file"
maxicom cli -q sleep 500

# 3. Check that U-Boot got it all: it keeps the size, in hex, in filesize
hex=$(printf %x "$size")
maxicom cli -q send 'printenv filesize\r' ';' wait-for "filesize=$hex" > /dev/null
echo "Loaded"

# 4. Run your command, if you gave one
if [ -n "$2" ]; then
  maxicom cli -q send "$2\r"
fi

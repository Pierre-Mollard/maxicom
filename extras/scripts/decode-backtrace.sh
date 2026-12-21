#!/usr/bin/env bash
#
# Show where a crash happened: the function, file and line behind each code
# address the board prints, while maxicom stays open.
#
#   ./decode-backtrace.sh build/firmware.elf
#
# Give it the ELF file of the firmware running on the board, built with debug
# info (-g). Leave the script open next to maxicom: it starts with what maxicom
# has already received, then follows the board. Ctrl-C stops it.
#
# Before: install addr2line (in the binutils package), and set this in maxicom's
# config.toml:
#
#   [api]
#   enabled = true
#
# If your addr2line can't read the file, name your toolchain's:
#
#   ADDR2LINE=arm-none-eabi-addr2line ./decode-backtrace.sh build/firmware.elf

elf=$1
if [ ! -f "$elf" ]; then
  echo "Usage: $0 <firmware.elf>" >&2
  exit 2
fi

# 1. Take the bytes the board sends
# 2. Keep the addresses: 0x and 8 hex digits
# 3. Find each one's function, file and line
# 4. Drop the ones that aren't code, which addr2line shows as ??
maxicom cli rx --follow |
  grep --line-buffered -aoE '0x[0-9a-fA-F]{8}' |
  "${ADDR2LINE:-addr2line}" -apfiC -e "$elf" |
  grep --line-buffered -vF ': ?? '

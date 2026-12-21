#!/usr/bin/env bash
#
# Run a command that needs the serial port while maxicom stays open: maxicom
# lets go of the port, says what is going on in a popup, then takes it back.
#
#   ./with-port.sh "Flashing" idf.py flash
#   ./with-port.sh "Flashing" make upload && maxicom cli -q board-reset
#
# The first argument is the popup's text, the rest is the command. The script
# ends with the command's exit code, so the board is reset above only when the
# flash worked.
#
# Before: start maxicom (newer than 0.1.9) on the board, and set these in its config.toml:
#
#   [api]
#   enabled = true
#   device = "on"

if [ $# -lt 2 ]; then
  echo "Usage: $0 <text> <command> [arguments...]" >&2
  exit 2
fi
text=$1
shift

# Every call to maxicom goes through here. With several maxicoms running, name
# yours: maxicom cli -q --instance <name> "$@"
cli() {
  maxicom cli -q "$@"
}

# 1. maxicom lets go of the port. If it can't, stop here
cli detach || exit

# 3. When the script ends, whatever the reason, maxicom takes the port back,
#    with a second try for a USB port that is slow to come back
give_back() {
  result=$?
  if ! { cli attach || { sleep 2; cli attach; }; }; then
    echo "$0: maxicom didn't take the port back" >&2
    # a command that worked doesn't hide it
    [ $result -ne 0 ] || result=1
  fi
  cli narrate off
  exit $result
}
trap give_back EXIT

# 2. Run the command. With this trap, Ctrl-C stops the command but not the
#    script, so step 3 still runs
trap : INT
cli narrate "$text"
"$@"

#!/usr/bin/env bash
#
# Flash an ESP32 while maxicom stays open, then show its whole boot log.
#
#   ./esp32-flash.sh                          runs idf.py flash
#   ./esp32-flash.sh -p /dev/ttyUSB1 flash    runs idf.py with your arguments
#
# Before: load ESP-IDF in this shell (its export.sh), start maxicom on the
# board, and set these in maxicom's config.toml:
#
#   [api]
#   enabled = true
#   device = "on"
#
# For another board or tool, copy this file and change steps 2 and 4.
# With several maxicoms running, name yours: maxicom cli --instance <name> ...

# 1. maxicom lets go of the port. If it can't, stop here
maxicom cli detach || exit

# Say it in a popup in maxicom, taken away when the script ends
maxicom cli narrate "Flashing"
trap 'maxicom cli narrate off' EXIT

# 2. Flash. With this trap, Ctrl-C stops idf.py but not the script, so maxicom
#    still gets the port back
trap : INT
idf.py "${@:-flash}"
result=$?

# 3. maxicom takes the port back, with a second try for a USB port that is
#    slow to come back
maxicom cli attach || { sleep 2; maxicom cli attach; } || exit

# 4. If the flash worked, reset the board: RTS holds it in reset for 100 ms.
#    Remove this if your profile's on_open resets it already
if [ $result -eq 0 ]; then
  maxicom cli 'dtr off; rts on; sleep 100; rts off'
fi

exit $result

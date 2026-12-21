# Extras

Files for maxicom that aren't part of the app: take the ones you want.

| File | For |
| --- | --- |
| [`profiles/esp32.toml`](profiles/esp32.toml) | ESP32 boards: ESP-IDF's log colors, reset and bootloader keys, crash notices |
| [`profiles/arduino.toml`](profiles/arduino.toml) | Arduino boards: the serial plotter format |
| [`scripts/esp32-flash.sh`](scripts/esp32-flash.sh) | Flash an ESP32 while maxicom stays open |
| [`scripts/with-port.sh`](scripts/with-port.sh) | Run any command that needs the serial port while maxicom stays open |
| [`scripts/decode-backtrace.sh`](scripts/decode-backtrace.sh) | Show the function, file and line behind the addresses of a crash |
| [`scripts/uboot-load.sh`](scripts/uboot-load.sh) | Load a file into a board's memory through U-Boot, with no network |

How to install and use them:
[Extras](https://pierre-mollard.github.io/maxicom/extras.html) in the user
guide. How to propose one: [CONTRIBUTING.md](../CONTRIBUTING.md#extras).

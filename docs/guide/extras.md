# Extras

maxicom works the same with any device, and its own files name no board or
vendor. For some common boards, we offer extra files on the side: profiles
and scripts. They aren't installed with maxicom. You take the ones you want
from the
[`extras` folder](https://github.com/Pierre-Mollard/maxicom/tree/main/extras)
of its repository.

| Extra | For |
| --- | --- |
| [`profiles/esp32.toml`](#esp32) | ESP32 boards: log colors, reset and bootloader keys, crash notices |
| [`profiles/arduino.toml`](#arduino) | Arduino boards: the serial plotter format |
| [`scripts/esp32-flash.sh`](#flashing-an-esp32) | Flashing an ESP32 while maxicom stays open |

They're plain text files, so read them, change them, or copy one to start
your own.

## Installing a profile

Copy the file into the `profiles` folder, next to `config.toml`. On Linux,
for the `esp32` profile:

```bash
cd ~/.config/maxicom/profiles
curl -fLO https://raw.githubusercontent.com/Pierre-Mollard/maxicom/main/extras/profiles/esp32.toml
```

On macOS and Windows the folder is elsewhere, see
[Where its files are](install.md#where-its-files-are). The profiles popup
(`Ctrl-a P`) shows its path too, and `c` copies it.

Then give the profile to a link, in `links.toml`:

```toml
[[link]]
name = "board"
address = "/dev/ttyUSB0"
profiles = ["esp32"]
```

Or try it once with `maxicom /dev/ttyUSB0 --profile esp32`. See
[Profiles](profiles.md) for everything a profile can do.

maxicom never changes a profile in your folder. To get a newer version, copy
the file again.

## The profiles

### esp32

For ESP32 boards running ESP-IDF firmware.

| Part | Does |
| --- | --- |
| Log colors | Colors each line by its level: `E` red, `W` yellow, `I` blue, `D` and `V` dimmed |
| `Ctrl-a h` | Resets the board through RTS |
| `Ctrl-a H` | Starts the bootloader, ready to flash |
| `usb-bootloader` | A command that starts the bootloader of the chips with a native USB port |
| Crash triggers | A notice on each crash, and mark `c` on its line: a panic, `abort()`, a stack overflow, the task watchdog, a brownout |
| On load | Switches to line mode |
| On open | Nothing. Uncomment `on_open` in the file to reset the board each time the link opens |

The reset commands drive RTS and DTR, so keep flow control off on the link.
They suit the usual auto-reset circuit: if your board's is different, change
the sequences in the file.

### arduino

For sketches that print numbers with `Serial.print`.

| Part | Does |
| --- | --- |
| `serial-plotter` | A [plot](plots.md) that reads `temp:23.4,hum:51` or bare numbers, as the Arduino IDE's serial plotter does |
| On load | Switches to line mode |

## The scripts

### Flashing an ESP32

Only one program can use a serial port at a time, so maxicom has to let go
of it while you flash. `esp32-flash.sh` does it for you:

1. maxicom detaches from the port.
2. `idf.py` flashes the board.
3. maxicom attaches again, even when the flash failed or you stopped it with
   Ctrl-C.
4. If the flash worked, the board is reset, so you see its whole boot log.

A "Flashing" popup shows in maxicom until the script ends.

It runs in bash, on Linux and macOS. Download it once and make it
executable:

```bash
curl -fLO https://raw.githubusercontent.com/Pierre-Mollard/maxicom/main/extras/scripts/esp32-flash.sh
chmod +x esp32-flash.sh
```

The script drives maxicom through its [API](api.md), which must be on and
allowed to reach the device. In `config.toml`:

```toml
[api]
enabled = true
device = "on"
```

Then, with maxicom open on the board, and ESP-IDF loaded in another terminal:

```bash
./esp32-flash.sh                          # runs idf.py flash
./esp32-flash.sh -p /dev/ttyUSB1 flash    # runs idf.py with your arguments
```

Without `-p` or the `ESPPORT` variable, `idf.py` looks for a board itself.
Set one of them when several boards are plugged in.

### Writing your own

The script is short and commented, to serve as a model. For another board,
copy it and change two steps: the command that flashes, and the one that
resets the board. [From the shell](api.md#from-the-shell-maxicom-cli) lists
what `maxicom cli` can do, and [Scripting](scripting.md) goes further.

## Proposing one

Your board isn't here? Its profile could help others:
[CONTRIBUTING.md](https://github.com/Pierre-Mollard/maxicom/blob/main/CONTRIBUTING.md#extras)
says what makes a good extra.

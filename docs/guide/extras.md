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
| [`scripts/with-port.sh`](#lending-the-port-to-a-command) | Running any command that needs the serial port while maxicom stays open |
| [`scripts/decode-backtrace.sh`](#decoding-a-crash) | Showing the function, file and line behind the addresses of a crash |
| [`scripts/uboot-load.sh`](#loading-a-file-through-u-boot) | Loading a file into a board's memory through U-Boot, with no network |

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

### Lending the port to a command

`with-port.sh` does the same for any board and any tool. Give it the text to
show in maxicom, then the command to run:

```bash
./with-port.sh "Flashing" make upload
```

maxicom detaches, the command runs, and maxicom attaches again, even when
the command failed or you stopped it with Ctrl-C. The popup with your text
shows until the script ends.

The script ends with the command's exit code, or 1 if the command worked
but maxicom couldn't take the port back. It doesn't reset the board: add
that after it, for when the command worked:

```bash
./with-port.sh "Flashing" make upload && maxicom cli -q board-reset
```

`board-reset` pulses DTR, which resets most boards. You can
[change it](keybindings.md) for yours.

It needs a maxicom newer than 0.1.9. Download it the same way, with the same
`[api]` settings as above:

```bash
curl -fLO https://raw.githubusercontent.com/Pierre-Mollard/maxicom/main/extras/scripts/with-port.sh
chmod +x with-port.sh
```

### Decoding a crash

When firmware crashes, it often prints only addresses, such as `0x400dde20`.
`decode-backtrace.sh` finds the code behind them. Give it the ELF file your
build made, and leave it open in a terminal next to maxicom:

```bash
./decode-backtrace.sh build/firmware.elf
```

```text
0x400dde20: app_main at /home/me/firmware/main/main.c:25
0x400d73de: main_task at /home/me/esp-idf/components/freertos/app_startup.c:154
```

It starts with what maxicom has already received, so you can run it after
the crash. Then it follows the board until you press Ctrl-C.

- The ELF file must be the one of the firmware on the board, built with
  debug info (`-g`). With another build, the lines shown are wrong.
- It looks at every address the board prints, `0x` and 8 hex digits, and
  leaves out the ones that aren't code.
- It needs `addr2line`, from the `binutils` package. If yours can't read the
  file, name your toolchain's:
  `ADDR2LINE=arm-none-eabi-addr2line ./decode-backtrace.sh build/firmware.elf`.

It only reads, so `enabled = true` in `[api]` is enough. To download it:

```bash
curl -fLO https://raw.githubusercontent.com/Pierre-Mollard/maxicom/main/extras/scripts/decode-backtrace.sh
chmod +x decode-backtrace.sh
```

### Loading a file through U-Boot

When a board has no network, or its flash is broken, U-Boot can still take a
file through the serial port. `uboot-load.sh` does the whole exchange:

```bash
./uboot-load.sh kernel.itb                        # loads it, stays in U-Boot
./uboot-load.sh kernel.itb 'bootm ${loadaddr}'    # then boots it
```

1. It waits for U-Boot's prompt, for a minute at most. Reset the board, unless
   it's at the prompt already: the script stops the autoboot.
2. It starts U-Boot's `loady` and [uploads](file-transfers.md) the file.
   maxicom shows the progress.
3. It checks that U-Boot got the whole file.
4. It runs your U-Boot command, if you gave one.

The file goes to the board's memory, at U-Boot's `${loadaddr}`. Nothing is
written to the flash, unless your command does it. Keep the single quotes
around the command, or your shell replaces `${loadaddr}` itself. The script
sends the command and doesn't wait for its result: look at it in maxicom.

A serial port is slow: at 115200 baud, count about a minute and a half per
megabyte.

It needs a maxicom newer than 0.1.9, `loady` in your U-Boot, and the same
`[api]` settings as for [flashing an ESP32](#flashing-an-esp32). If your
U-Boot's prompt isn't `=> `, change it at the top of the script.

```bash
curl -fLO https://raw.githubusercontent.com/Pierre-Mollard/maxicom/main/extras/scripts/uboot-load.sh
chmod +x uboot-load.sh
```

### Writing your own

These scripts are short and commented, to serve as models. To flash another
board with a single script, copy `esp32-flash.sh` and change two steps: the
command that flashes, and the one that resets the board. [From the shell](api.md#from-the-shell-maxicom-cli) lists
what `maxicom cli` can do, and [Scripting](scripting.md) goes further.

## Proposing one

Your board isn't here? Its profile could help others:
[CONTRIBUTING.md](https://github.com/Pierre-Mollard/maxicom/blob/main/CONTRIBUTING.md#extras)
says what makes a good extra.

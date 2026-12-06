# Install

maxicom is a single binary and needs no system library. You can download a
prebuilt binary or build it yourself.

Checking it before installing it at work? [Security and data](security.md)
says what it connects to, reads and writes, and
[Check a download](#check-a-download) how to verify a release.

## Prebuilt binaries

Each release on the
[releases page](https://github.com/Pierre-Mollard/maxicom/releases) comes
with an archive per platform. Each archive holds the binary, the README, the
licenses and the [shell completion](shell-completion.md) scripts.

### Which archive to pick

The archive name says which processor and which system it is built for.

| Archive | Processor | Systems |
| --- | --- | --- |
| `maxicom-x86_64-unknown-linux-musl.tar.gz` | Intel or AMD, 64-bit | Any Linux distribution with kernel 3.2 or newer |
| `maxicom-aarch64-unknown-linux-musl.tar.gz` | ARM, 64-bit | Any Linux distribution with kernel 3.2 or newer: Raspberry Pi 3, 4 and 5 with a 64-bit OS, ARM servers, Jetson boards |
| `maxicom-x86_64-apple-darwin.tar.gz` | Intel | macOS on Intel Macs |
| `maxicom-aarch64-apple-darwin.tar.gz` | Apple Silicon (M1 and later) | macOS 11 and newer |
| `maxicom-x86_64-pc-windows-msvc.zip` | Intel or AMD, 64-bit | Windows 10 and 11; also Windows 11 on ARM, through its x64 emulation |

On Linux, `uname -m` prints the processor: `x86_64` or `aarch64`. If it
prints `armv7l` or `armv6l`, the system is 32-bit (for example the 32-bit
Raspberry Pi OS). There is no binary for it, so
[build from source](#build-from-source).

The Linux binaries are built with musl and linked statically. They don't
depend on the system's C library (glibc), so the same binary runs on new
distributions, old ones like RHEL 7 and 8, and Alpine.

### glibc builds

Some releases also come with Linux binaries linked against glibc, for testing
on real targets. They are rare: most releases won't have them. Each one is
built against an old glibc version and runs on that version and every newer
one.

| Archive | glibc | Systems |
| --- | --- | --- |
| `maxicom-<processor>-unknown-linux-gnu-glibc2.17.tar.gz` | 2.17 or newer | RHEL and CentOS 7, Debian 8, Ubuntu 14.04, Amazon Linux 2, SLES 12, and everything newer |
| `maxicom-<processor>-unknown-linux-gnu-glibc2.28.tar.gz` | 2.28 or newer | RHEL, Rocky and Alma 8, Debian 10, Ubuntu 20.04, Fedora 29, and everything newer |

`<processor>` is `x86_64` or `aarch64`, as in the table above. `ldd
--version` prints the system's glibc version on its first line.

The musl binary is the one to use. The glibc build differs in one way that
matters to maxicom: it resolves host names the way the rest of the system
does, through `/etc/nsswitch.conf`. With it, a [TCP link](tcp-links.md) can
use a `.local` mDNS name (avahi) or a host known only to LDAP. The musl
binary only reads `/etc/hosts` and asks the DNS servers in
`/etc/resolv.conf`.

### Download

The archive names don't change between versions, so this link always points
to the newest release. On Linux, for example:

```bash
curl -L https://github.com/Pierre-Mollard/maxicom/releases/latest/download/maxicom-x86_64-unknown-linux-musl.tar.gz | tar xz
mkdir -p ~/.local/bin
mv maxicom-x86_64-unknown-linux-musl/maxicom ~/.local/bin/
```

The binaries aren't signed. If macOS refuses to open maxicom because the
developer can't be verified, remove the quarantine flag the browser put on
it: `xattr -d com.apple.quarantine maxicom`. On Windows, SmartScreen may
warn the first time; choose **More info**, then **Run anyway**.

### Debian, Ubuntu, Fedora and RHEL packages

Since 0.1.7, each release also comes with a `.deb` and an `.rpm` of the same
static binary, for both processors:
`maxicom-<processor>-unknown-linux-musl.deb` and `.rpm`. They install
`maxicom` in `/usr/bin`, the [shell completion](shell-completion.md) scripts
where bash, zsh and fish look for them, and the README and licenses. They
depend on nothing, so one package installs on old and new releases alike,
from RHEL 7 on.

```bash
curl -LO https://github.com/Pierre-Mollard/maxicom/releases/latest/download/maxicom-x86_64-unknown-linux-musl.deb
sudo apt install ./maxicom-x86_64-unknown-linux-musl.deb

curl -LO https://github.com/Pierre-Mollard/maxicom/releases/latest/download/maxicom-x86_64-unknown-linux-musl.rpm
sudo dnf install ./maxicom-x86_64-unknown-linux-musl.rpm   # yum on RHEL 7, zypper on openSUSE
```

The `.rpm` is signed with maxicom's release key. Import the key once, after
checking its fingerprint is
`56D2 1518 A53B C20E F5F9  DB64 584C C193 0BDB FEFF`:

```bash
curl -LO https://github.com/Pierre-Mollard/maxicom/releases/latest/download/maxicom-rpm.asc
gpg --show-keys maxicom-rpm.asc
sudo rpm --import maxicom-rpm.asc
```

`dnf` and `rpm` then check the package's signature as they install it, and
`rpm -K maxicom-x86_64-unknown-linux-musl.rpm` checks it alone. Without the
key, `dnf` still installs the package with a warning, and plain `rpm -i`
refuses it on recent Fedora, which requires signatures.

They come from no package repository, so the system doesn't update them:
install the next release's the same way. `sudo apt remove maxicom` or
`sudo dnf remove maxicom` removes it. You still join the serial port's group
yourself, see [Permissions](#permissions).

### Check a download

`SHA256SUMS`, next to the archives, says whether a download arrived whole. In
the folder holding the archive:

```bash
curl -LO https://github.com/Pierre-Mollard/maxicom/releases/latest/download/SHA256SUMS
sha256sum --check --ignore-missing SHA256SUMS
```

Since 0.1.7, every file of a release is also attested: GitHub signs that it
was built by maxicom's release workflow, from this repository, at the
release's tag. The [GitHub CLI](https://cli.github.com) checks it, and can
require the tag:

```bash
gh attestation verify maxicom-x86_64-unknown-linux-musl.tar.gz \
  --repo Pierre-Mollard/maxicom --source-ref refs/tags/v0.1.7
```

It fails for a file changed after the build, or built anywhere else.

`maxicom-sbom.cdx.json` is the release's software bill of materials, in
CycloneDX: every crate built into maxicom for every platform, with its
version and license, as `Cargo.lock` pins them. It is attested too, for each
archive:

```bash
gh attestation verify maxicom-x86_64-unknown-linux-musl.tar.gz \
  --repo Pierre-Mollard/maxicom --predicate-type https://cyclonedx.org/bom
```

## Build from source

maxicom builds with Rust 1.85 or newer (edition 2024), which you can get
from [rustup](https://rustup.rs).

```bash
cargo install maxicom                                              # from crates.io
cargo install --git https://github.com/Pierre-Mollard/maxicom      # the latest code
```

From a clone, run `cargo build --release`. The binary is then
`target/release/maxicom`.

## Check it works

Run `maxicom --version`. `maxicom --help` lists the options.

To complete the options and your saved links with Tab, set up
[shell completion](shell-completion.md).

## Linux

### Port names

| Name | Used for |
| --- | --- |
| `/dev/ttyUSB0` | USB-UART adapters: CP210x, CH340, FTDI |
| `/dev/ttyACM0` | Boards with native USB: Arduino, STM32, ESP32-S3 |
| `/dev/ttyS0` | On-board UARTs |

### Permissions

Serial ports belong to a group: `dialout` on Debian, Ubuntu and Fedora,
`uucp` on Arch. Join it once, then log out and back in:

```bash
sudo usermod -aG dialout "$USER"
```

Until you do, the port fails to open with a permission error. The
[directory](directory.md)'s test also points it out, naming the group that
owns the port: `no access: join dialout`.

## macOS

Ports are named `/dev/cu.usbserial-XXXX`, `/dev/cu.usbmodemXXXX` or
`/dev/cu.SLAB_USBtoUART`.

Use the `cu.` names. A `tty.` name waits for the carrier line, which most
boards don't drive, so it never opens.

You don't have to type the name: the directory (`Ctrl-a d`) lists the ports.

## Windows

Ports are named `COM3`, `COM4`... The device path form works too:
`maxicom \\.\COM10`.

Run maxicom in Windows Terminal, the default terminal on Windows 11. The
older console window isn't tested.

There is no group to join, but only one program can open a port at a time.
Close the Arduino IDE's serial monitor or PuTTY first.

### The installer

Since 0.1.7, each release also comes with `maxicom-x86_64-pc-windows-msvc.msi`.
It installs maxicom in `C:\Program Files\maxicom\bin`, with the README and
the licenses one folder up, and adds that folder to the system `PATH`: open a
new terminal and `maxicom` runs from anywhere. It needs administrator
rights. A newer `.msi` replaces the version installed; **Installed apps** in
the Settings (or `msiexec /x maxicom-x86_64-pc-windows-msvc.msi`) removes it.

The installer asks where to install and lets you leave out the `PATH`
change. For a silent install, as a deployment tool does:

```powershell
msiexec /i maxicom-x86_64-pc-windows-msvc.msi /qn
```

Like the `.zip`, the installer isn't signed: SmartScreen may warn before it
runs.

## WSL2

WSL2 doesn't see the PC's USB ports by itself. You have three options:

- **Forward the adapter** with
  [usbipd-win](https://github.com/dorssel/usbipd-win): run
  `usbipd attach --wsl --busid <id>` in Windows, and the port shows up as
  `/dev/ttyUSB0` in WSL.
- **Run the Windows build** of maxicom instead.
- **Reach the board over TCP**, through a TCP-UART bridge in its firmware or
  ser2net on another machine. See [TCP links](tcp-links.md).

## Where its files are

| | Linux | macOS | Windows |
| --- | --- | --- | --- |
| Config | `~/.config/maxicom/` | `~/Library/Application Support/maxicom/` | `%APPDATA%\maxicom\` |
| Session backups | `~/.cache/maxicom/sessions/` | `~/Library/Caches/maxicom/sessions/` | `%LOCALAPPDATA%\maxicom\sessions\` |

On Linux, `XDG_CONFIG_HOME` and `XDG_CACHE_HOME` move them.

- `maxicom --cache-dir` prints the backups folder, handy for
  `cd "$(maxicom --cache-dir)"`.
- The settings popup shows the config folder, and `C` copies its path.

The config files are written with their defaults on the first start. See
[Settings](settings.md).

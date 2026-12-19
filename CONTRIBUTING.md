# Contributing

Issues and pull requests are welcome. This page covers building maxicom,
checking a change the way CI does, trying it without hardware, and the rules
the code follows.

## Building

```bash
cargo build
cargo run -- /dev/ttyUSB0
```

The `profiling` profile is a release build with debug symbols, for the
profiler (see [Profiling](#profiling)).

## Checking a change

CI runs these on each pull request and each push to `main`: the format and
dependency checks once, clippy, the tests and a release build on Linux, macOS
and Windows. Run them before opening a pull request:

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo deny check   # needs `cargo install cargo-deny`
```

`cargo deny check` (set up in `deny.toml`) checks the dependencies: their
licenses, where they come from, and the [RustSec](https://rustsec.org)
advisories, so a dependency with a known vulnerability, a yanked version or an
unmaintained crate fails it.

### Windows and macOS from Linux or WSL

The Windows build and its tests work from WSL, which runs the Windows test
binaries directly:

```bash
rustup target add x86_64-pc-windows-gnu
sudo apt install mingw-w64
cargo build --release --target x86_64-pc-windows-gnu
cargo test --target x86_64-pc-windows-gnu
```

macOS can only be checked, not linked or run, without a Mac:

```bash
rustup target add aarch64-apple-darwin
cargo clippy --all-targets --target aarch64-apple-darwin -- -D warnings
```

CI builds and tests the real macOS target.

## Tests

The tests of a module live in one mirror tree under `src/tests/`, not next to
the code. A module points to its file:

```rust
#[cfg(test)]
#[path = "tests/link.rs"]
mod tests;
```

`src/link.rs` has its tests in `src/tests/link.rs`, `src/app/device.rs` in
`src/tests/app/device.rs`. A new test goes in the module's mirror file.

## Trying it without hardware

These scripts make a fake device with `socat`, and say how to open it.

- A local shell behind a pty, to try interactive programs:

  ```bash
  ./scripts/run_shell.sh
  cargo run --bin maxicom --profile profiling -- --baudrate 115200 --device /tmp/maxicom-shell-test
  ```

- `fake_device`, a (very) dumb device. It's an example
  (`examples/fake_device.rs`, `cargo run --example fake_device`), so
  `cargo install` never installs it:

  ```bash
  ./scripts/run_fake.sh
  cargo run --bin maxicom --profile profiling -- --baudrate 115200 --device /tmp/maxicom
  ```

- A device over TCP (`tcp://` links): a shell on `127.0.0.1:4000`, one per
  connection, or a real serial port shared like ser2net:

  ```bash
  ./scripts/run_tcp.sh                            # zsh on port 4000
  ./scripts/run_tcp.sh 4000 /dev/ttyUSB0 115200   # bridge a serial port
  cargo run --bin maxicom -- --device tcp://127.0.0.1:4000
  ```

## Port locks with another user

`scripts/test_lock_minicom.sh` checks that maxicom refuses a port another
user's minicom holds first. It needs docker and the musl target
(`rustup target add x86_64-unknown-linux-musl`), and isn't part of
`cargo test` or CI. In a container, user `other` runs minicom on a socat
pty, then user `me` runs the ignored test `other_users_minicom_refused` from
a static test binary built here:

```bash
./scripts/test_lock_minicom.sh                              # RHEL 9 (Rocky): minicom locks through lockdev
./scripts/test_lock_minicom.sh rockylinux/rockylinux:10     # also almalinux:8, fedora:latest
./scripts/test_lock_minicom.sh debian:stable                # Debian: minicom's own lock files
./scripts/test_lock_minicom.sh debian:stable /dev/board     # minicom opens an alias in /dev
```

It prints the lock files minicom left, then the test's result. An alias
outside `/dev` (`/tmp/myboard`) fails on purpose: on Debian minicom's lock
file can't be led back to the port (see the guide's Port locks page), and on
RHEL minicom refuses to start ("Cannot create lockfile"), so the port is
free.

`scripts/lock_matrix.sh` goes wider: in Rocky 9, Debian and Ubuntu
containers (or the images given), maxicom first then minicom and the other
way, the second program run by the same user, another user or root (as
`sudo`), each one opening the port as the device, an alias in `/dev` or an
alias outside `/dev`. It prints a grid telling, for each case, whether the
second program was kept out (`ok`) or both hold the port (`BOTH`). It takes
about 6 minutes:

```bash
./scripts/lock_matrix.sh
./scripts/lock_matrix.sh fedora:latest almalinux:8
```

## Generated character widths

`src/glyphs/unsure_width.rs` is generated, never edited by hand. It lists the
characters a host terminal may draw wider or narrower than ratatui counts
them, which maxicom draws as a marker so the screen doesn't drift
(`draw_unsure_width`). A Rust tool of its own writes it from the Unicode data
files:

```bash
tools/widths/fetch.sh    # Unicode data files into target/ucd
cargo run --release --manifest-path tools/widths/Cargo.toml --target-dir target/widths
cargo run --release --manifest-path tools/widths/Cargo.toml --target-dir target/widths -- --list | less
```

The last command prints every character the table holds, with its name and
why. Run the generator again when `unicode-width` changes in `Cargo.lock`
(after a ratatui or vt100 update) or a new Unicode version comes out: see
[tools/widths](tools/widths/README.md) for what to change and how the table is
built.

The tool itself was AI generated and not reviewed.

## Profiling

A flame chart with [samply](https://github.com/mstange/samply):

```bash
cargo build --bin maxicom --profile profiling
samply record ./target/profiling/maxicom --baudrate 115200 --device /tmp/maxicom-shell-test
```

## The documentation

The user guide is in `docs/guide/`, one Markdown file per chapter, in the
order of `docs/guide/SUMMARY.md`. A change that a user would notice goes in
its chapter, and in [CHANGELOG.md](CHANGELOG.md) under Unreleased.

- Read the guide as a website while editing it (needs
  [mdBook](https://rust-lang.github.io/mdBook/), `cargo install mdbook`); the
  page reloads on each save:

  ```bash
  mdbook serve docs --open
  ```

- The French guide is in `docs/guide/fr/`, one page per English page. A change
  to an English page goes in the French one too; technical words, keys,
  settings and messages stay in English. `tidy` gives the headings their
  English ids, `check` (run by CI) says what differs between the two, and
  `build` writes both sites to `docs/book/`:

  ```bash
  python3 tools/docs/guide.py tidy
  python3 tools/docs/guide.py check
  python3 tools/docs/guide.py build
  ```

- Redo the guide's screenshots (`docs/guide/images/`) after a UI change, see
  [tools/screenshots](tools/screenshots/README.md) for what it needs:

  ```bash
  python3 -I tools/screenshots/shots.py
  ```

- `.markdownlint.yaml` and `.marksman.toml` set up the Markdown linters, as
  editors like Neovim and VS Code run them.

## Rules the code follows

- **maxicom never starts another program.** No `std::process::Command` for
  an opener, an editor or a shell. Give the user the data instead: copy a
  path, print it with a command-line option.
- **maxicom never sends anything to the device on its own.** Only what the
  user types, binds to a key, or arms as a trigger, and the answers to the
  queries the device itself sends. It can't know whether a shell, a
  bootloader or a binary upload is listening.
- **The code never names a board, a chip or a vendor.** `src/` holds generic
  mechanisms (named commands, triggers, highlights, plots, DTR / RTS); what a
  board needs goes in an [extra](#extras). The code never branches on a
  profile's name. The same goes for what maxicom installs or shows by
  default: config files, popups, completions. Tests, hardware facts and the
  docs can name boards.
- **Visibility is private or `pub`.** No `pub(crate)` or `pub(super)`: a
  child module already sees its parent's private items.

### Extras

`extras/` holds files offered next to maxicom, never installed with it:
profiles in `extras/profiles/`, scripts in `extras/scripts/`. A new one:

- helps many people, with something that isn't easy to find elsewhere: a
  reset sequence, the crash messages of a framework;
- was tried on the real hardware: say which board in the pull request;
- is short and commented, since people read it to write their own;
- has its line in `extras/README.md` and its section in the guide's Extras
  page, in English and in French.

A profile is added to `EXTRAS` in `src/tests/configs/profiles.rs` too, so the
tests check that it still loads. Run `shellcheck` on a shell script.

### Telling the user something: reports and events

A message to the user comes from one of two places, never from a `notify_*`
call deep in the code:

- **An action reports.** A key, a click, a popup's answer and each command of
  a command line are actions. What an action says comes back as a
  `commands::report::Report`: its notes, then its failure if it failed. A
  function that does one thing returns its `Note` or its `Report`. The
  functions that dispatch actions (`update_from`, `update_action_app`, copy
  mode, search) add them to the `&mut Report` of the action they run.
  `App::present` then shows the report for whoever started the action (its
  `Origin`): toasts, and a failed command stops the rest of its command line.
- **Something that happens on its own is an event.** The link lost, a
  transfer done, a trigger fired: nobody asked for it right then, so nobody
  waits for an answer. It is an `event::Event`, published with `App::emit`.
  Each event writes its own note, so its wording lives in `src/event.rs`.

A command whose result comes later, like an `open` that connects or a `mash`
that waits for its text, still reports to the command line that waits for
it. What everyone sees meanwhile, "Opened /dev/ttyUSB0", is an event.

### Adding a setting

A setting is a field and its default in its struct, in `src/configs/`. Serde
writes it in the generated file, so its default lives in one place.

The comments of the generated files are in `src/configs/comments.rs`, keyed by
field. A new enum needs its `values:` comment, and a test fails without one or
when the list differs from what serde accepts. Other keys only get a comment
for choices that can't be guessed, like `1 or 2`. A comment never mentions a
default value, since it would go stale.

Then describe the setting in the guide.

## Commit messages

A conventional prefix and a short lowercase summary:

| Prefix | For |
| --- | --- |
| `feat:` | A new feature, or a change users see |
| `fix:` | A bug fix |
| `refactor:` | Code changed without changing behavior |
| `test:` | Tests only |
| `doc:` | Documentation only |
| `conf:` | Configuration, CI, packaging |

For example:

```text
fix: ctrl-c goes to the device, clears the line input first in line mode
```

## License

Unless you explicitly state otherwise, any contribution intentionally
submitted for inclusion in maxicom by you, as defined in the Apache-2.0
license, shall be dual licensed under the
[Apache License, Version 2.0](LICENSE-APACHE) and the
[MIT license](LICENSE-MIT), without any additional terms or conditions.

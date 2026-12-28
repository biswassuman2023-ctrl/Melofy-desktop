# Development

## Setup

Windows 10 or 11, 64-bit. Git, and for one licence script Node.js.

**Tool chain:** Rust 1.101 for `x86_64-pc-windows-gnu`, with gcc and cmake (MinGW-w64). `dev.cmd` runs cargo with the right tools:

1. If the folder `.toolchain` exists, it uses the portable copy in there. The owner's project folder has one. It is ignored by Git.
2. Otherwise it uses what is installed: [rustup](https://rustup.rs) with `rustup default stable-x86_64-pc-windows-gnu`, and a MinGW-w64 with gcc and cmake on the `PATH`.

`.toolchain` holds `rustup/`, `cargo/` and `gcc/mingw64/`. It can be copied to another computer as it is.

## Everyday commands

```powershell
.\dev.cmd build --release -p melofy-desktop      # melofy.exe
.\dev.cmd build --release -p melofy-window       # demo window with an invented library
.\dev.cmd check --workspace                      # quick check
```

A changed interface takes 2 to 3 minutes to build in release mode. `$env:CARGO_BUILD_JOBS = 8` leaves room for other work.

Try things without touching your own library:

```powershell
.\target\release\melofy.exe --data C:\Temp\melofy-test --folder D:\Music\Test --volume 0
```

`melofy.exe --help` is not a switch yet; the lists are in `apps/melofy-desktop/src/main.rs` and `crates/melofy-ui/src/options.rs`.

## Tests

The engine tests need generated audio files. Make them once (about 105 MB in `media/`, ignored by Git):

```powershell
.\dev.cmd run --release -p melofy-lab -- media media
```

Then:

```powershell
.\dev.cmd test --workspace
```

`dev.cmd` points `MELOFY_MEDIA` to `media/`. The files are original signals made by us, encoded partly by Windows itself. No real music is needed, and none may be added to the repository. Testing single packages rebuilds Slint with other settings, so testing the whole workspace is usually faster.

| Tool | Purpose |
|---|---|
| `node tools/pictures.js` | A picture of every screen in both appearances, compared with the approved ones in `tests/pictures` |
| `node tools/brand.js` | Makes the Windows icons from the logo in `assets/brand` |
| `tools/uia-check.ps1`, `uia-tree.ps1`, `accessibility.ps1` | What screen readers see |
| `tools/measure.ps1`, `gate.ps1`, `compare.ps1` | Measurements; only for Phase 9 or a concrete suspicion |
| `node tools/licences.js` | Rewrites `reports/dependencies.md`. Run after every change of dependencies |

Drawing: Melofy draws without the graphics card on ordinary screens. `--frames` works only with `--renderer femtovg`; otherwise set `SLINT_DEBUG_PERFORMANCE=refresh_lazy,console`.

Pictures, about a minute and a half. They are compared on the development computer only, because they need the fonts of its Windows:

```powershell
.\dev.cmd build --release --workspace --example preview
node tools\pictures.js target\release\examples\preview.exe target\pictures
```

`preview.exe --walk` goes through the program with keys only and checks 24 steps, without taking the focus. For online music: [STREAMING.md](STREAMING.md#measured-on-28-december-2026).

With little space on the disk, set `CARGO_INCREMENTAL=0`; the compiler then keeps no half-finished work.

`--only albums,settings` takes some of them; `--approve` makes the new pictures the approved ones, after the owner has agreed.

Set `MELOFY_TEST_PLACE=RIGHT,TOP` to open test windows on another screen. The numbers are the place of their upper right corner in pixels.

## Workflow

- GitHub runs [the checks](../.github/workflows/checks.yml) for every push and pull request: formatting, lint, tests, release build. Run the first two before a commit:

```powershell
.\dev.cmd fmt --all
.\dev.cmd clippy --workspace --all-targets --locked -- -D warnings
```

- Commits use the GitHub noreply address of the author, set for this repository only.
- `main` always builds and passes all tests. Work happens on short branches named after the task, for example `design/cover-grid`.
- One commit is one understandable change with its tests. Never rewrite published history.
- Before a commit: tests, and documents that the change makes wrong.
- The current phase and its limits are in the [roadmap](ROADMAP.md). New ideas go there under "After version 1.0" and not into the code.
- New faults go to [KNOWN_ISSUES.md](KNOWN_ISSUES.md), lasting decisions to [DECISIONS.md](DECISIONS.md).

## Rules for code

- Files and server answers are untrusted: limits, strict parsing, no panics.
- The audio callback allocates nothing and never waits.
- `unsafe` only in `melofy-platform` and in tests or examples, each with a `SAFETY` comment.
- Names and texts are our own; numbers need a reason. No code from other players: [LICENSING.md](../LICENSING.md).
- A new dependency needs an allowed licence, a line in [DECISIONS.md](DECISIONS.md), and a new licence list.
- No secrets, personal paths or real music in the repository. No telemetry.

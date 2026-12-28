# Melofy Desktop

A light, polished Windows player for music that people own or host themselves. Written in Rust with [Slint](https://slint.dev), with an audio engine of its own.

![Main window: the playing album on the left, album spines on the right](docs/concept/stage.png)

*Concept picture with invented albums. Pictures of the running program: [reports/pictures](reports/pictures).*

**State:** in development, not released. Melofy reads music folders and plays MP3, AAC and ALAC (M4A), FLAC, WAV, Ogg Vorbis and Opus. What comes next is in the [roadmap](docs/ROADMAP.md); what is missing is in [known issues](docs/KNOWN_ISSUES.md).

## Build and run

Needs Windows 10 or 11 (64-bit) and a Rust GNU tool chain with gcc and cmake: [setup](docs/DEVELOPMENT.md#setup).

```powershell
.\dev.cmd build --release -p melofy-desktop
.\target\release\melofy.exe
```

Then choose the folder with your music. Melofy only reads there. Its own data is in `%LOCALAPPDATA%\Melofy`.

Run the tests, after [making the test files](docs/DEVELOPMENT.md#tests) once:

```powershell
.\dev.cmd test --workspace
```

## Folders

| Folder | Contents |
|---|---|
| `apps/melofy-desktop` | **The product,** `melofy.exe` |
| `apps/melofy-window`, `apps/melofy-play` | Demo window with an invented library, console player |
| `crates/` | The parts: engine, library, interface and others. See [architecture](docs/ARCHITECTURE.md) |
| `assets/brand` | Logo, star and Windows icons of Melofy |
| `tests/pictures` | Reference pictures of all screens |
| `tools/` | Test files, measurements, pictures, licence list |
| `docs/` | Documents below |
| `reports/` | Results of Phase 1 and the list of dependencies |

## Documents

| Read | For |
|---|---|
| [ROADMAP](docs/ROADMAP.md) | Phases, scope and acceptance criteria |
| [ARCHITECTURE](docs/ARCHITECTURE.md) | How the program is built today |
| [DESIGN](docs/DESIGN.md) | Colours, type, components and their rules |
| [DEVELOPMENT](docs/DEVELOPMENT.md) | Setup, tests, workflow |
| [DECISIONS](docs/DECISIONS.md) | What was decided, and why |
| [KNOWN_ISSUES](docs/KNOWN_ISSUES.md) | Faults, limits and postponed tests |
| [LICENSING](LICENSING.md) | Independence rules and allowed licences |
| [Creative direction](docs/creative-direction.md) | The approved look |

## Licence

**Not decided yet.** Until then, no licence to use, change or distribute this code is granted. Parts by others keep their own licences: [dependencies](reports/dependencies.md), [Archivo font](crates/melofy-ui/fonts/OFL.txt).

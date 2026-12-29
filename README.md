# Melofy Desktop

A light, polished Windows player for online music and for the music on this computer. Written in Rust with [Slint](https://slint.dev), with an audio engine of its own.

![Main window: menu, album covers, the next songs and the player as panels of frosted glass above a blurred cover](tests/pictures/album-open-light.png)

*The running program with invented albums. More pictures: [tests/pictures](tests/pictures).*

**State:** in development, not released. Melofy searches and plays YouTube Music without an account, within [clear limits](docs/STREAMING.md). It also reads music folders and plays MP3, AAC and ALAC (M4A), FLAC, WAV, Ogg Vorbis and Opus. It shows lyrics that go along with the song, [from the internet or from your files](docs/LYRICS.md). It has crossfade, an equaliser, equal loudness, speed, a sleep timer, media keys, a tray icon, themes and a mini player. [Google account, Discord, Last.fm, listening together and playlists from Spotify](docs/CONNECTIONS.md) can be connected. What comes next is in the [roadmap](docs/ROADMAP.md); what is missing is in [known issues](docs/KNOWN_ISSUES.md).

## Build and run

Needs Windows 10 or 11 (64-bit) and a Rust GNU tool chain with gcc and cmake: [setup](docs/DEVELOPMENT.md#setup).

```powershell
.\dev.cmd build --release -p melofy-desktop
.\target\release\melofy.exe
```

An installer is made with [three steps](docs/RELEASE.md#steps).

Type in the field at the top to search YouTube Music, or open Home. F1 lists all keys. For your own files, choose the folder with your music. Melofy only reads there. Its own data is in `%LOCALAPPDATA%\Melofy`.

Run the tests, after [making the test files](docs/DEVELOPMENT.md#tests) once:

```powershell
.\dev.cmd test --workspace
```

## Folders

| Folder | Contents |
|---|---|
| `apps/melofy-desktop` | **The product,** `melofy.exe` |
| `apps/melofy-setup` | Installs, renews and removes Melofy |
| `apps/melofy-window`, `apps/melofy-play` | Demo window with an invented library, console player |
| `apps/melofy-relay` | Meeting place for listening together over the internet |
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
| [STREAMING](docs/STREAMING.md) | How online music works, and where Melofy stops |
| [CONNECTIONS](docs/CONNECTIONS.md) | Google account, Discord, Last.fm, listening together, Spotify |
| [DESIGN](docs/DESIGN.md) | Colours, type, components and their rules |
| [DEVELOPMENT](docs/DEVELOPMENT.md) | Setup, tests, workflow |
| [RELEASE](docs/RELEASE.md) | Making an installer and publishing updates |
| [DECISIONS](docs/DECISIONS.md) | What was decided, and why |
| [KNOWN_ISSUES](docs/KNOWN_ISSUES.md) | Faults, limits and postponed tests |
| [LICENSING](LICENSING.md) | Independence rules and allowed licences |
| [Creative direction](docs/creative-direction.md) | The look before Phase 3, for its history |

## Licence

**Not decided yet.** Until then, no licence to use, change or distribute this code is granted. Parts by others keep their own licences: [dependencies](reports/dependencies.md).

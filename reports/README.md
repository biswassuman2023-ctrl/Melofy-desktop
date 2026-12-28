# Melofy Desktop, Phase 1: five-minute guide

> **Historical report.** The prototypes became the product, whose guide is the [README](../README.md). Test counts and folder names below are those of the end of Phase 1; `melofy-prototype` is now this repository.

28 December 2026. Three prototypes, two recommendations, and what is missing.

## 1. Start (two minutes)

Open PowerShell in the folder `melofy-prototype`.

**Window**, with real sound at 60 % volume:

```powershell
.\dist\melofy-window.exe
```

**Lyrics**, the same program, opened in the full Stage:

```powershell
.\dist\melofy-window.exe --scene lyrics --play
```

**Playback alone**, in the console:

```powershell
.\dist\melofy-play.exe
```

The first start writes eight generated songs into `dist\songs` (about 140 MB) and needs some seconds. `melofy-play` also takes your own files or a folder: `.\dist\melofy-play.exe "D:\Music\Album"`. Nothing else on the computer is read, and nothing goes to the internet.

**Eight songs have sound:** the album *Low Tide Radio* and the first three songs of *Paper Lanterns*. The playlist *Songs you can hear* holds them all. The other entries are invented, to test the window with 50,000 songs.

## 2. Look at (two minutes)

| Try | What to see |
|---|---|
| **Listen** to the first three songs of *Low Tide Radio* in a row | They are one piece, cut twice. You should hear no cut |
| Click a spine | The album opens between its neighbours |
| `Ctrl K`, type "low" | Search in the visible list |
| Songs, press `End` | Row 50,000 at once |
| Click the big cover, or `F11` | Full Stage with lyrics; click a line to jump |
| Scroll in the lyrics | Following stops; "Back to now" returns |
| Menu, *Compact window* | The small player |
| Make the window narrow | The Stage becomes a strip at the bottom |
| Only the keyboard | Tab, arrows, Enter, Space; the focus has a visible frame |

Pictures: [window](pictures/album-open.png), [lyrics](pictures/lyrics.png), [compact](pictures/compact.png), [narrow](pictures/strip.png), [large](pictures/large.png), [names in other scripts](pictures/names.png), [all](pictures). The pictures with the old font are in [before](pictures/before).

### Compared with the concept pictures

- **Close:** colours, type, spines, the full-bleed cover, the transport and the compact window.
- **Different on purpose:** Search stands beside Menu in the second row. The cover in an open album is larger. The lyrics have a slowly moving background, which the brief asks for.
- **Weaker than the concept:** words that are not sung yet are lighter, so the sung part stands out less. The darker colour of the concept is hard to read on the moving background. The empty screen is plain.

## 3. Decisions (one minute)

| Question | Recommendation | Report |
|---|---|---|
| Audio design | **Change one point:** a thread for each deck. Keep the rest | [playback.md](playback.md) |
| Interface framework | **Keep Slint.** All nine measured conditions pass by their median. Smooth lyrics passes by a new rule, not by the original 16.7 ms. Two others need a person to finish them | [framework.md](framework.md) |
| Sources of music | **Keep the contract.** Local files, OpenSubsonic and an invented third source pass the same test, without any change elsewhere | [below](#sources-of-music) |
| Licences | **Clear.** No forbidden licence; Boost is approved. The font is Archivo, under the SIL Open Font License | [dependencies.md](dependencies.md) |

**Approved on 28 December 2026:** Slint stays, each deck gets its own thread, and the Boost licence is allowed. Reasons and open questions are in [DECISIONS.md](../docs/DECISIONS.md).

## 4. What is missing

- **Listening:** the owner played the demo songs on 28 December 2026 and reported "working flawlessly". One person, one computer; no real music yet.
- **Narrator itself was not run.** We read the same data that Narrator reads.
- **Not tried by hand:** a real move between two monitors, the Snap menu, unplugging a device.
- **Lyrics on a 144 Hz display** were calculated and not measured. They use about 13 % of one core; the target of 8 % is not reachable with Slint at this rhythm.
- **Postponed:** five runs of playback, rest and idle with the new build.
- **No real server.** OpenSubsonic ran only against our own fake server, without HTTPS, and not together with the engine.
- **One computer only.** The slower computer from the performance targets is still missing.
- **Known faults:** real full screen of the window frame leaves a border (the window does not use it). A damaged Ogg file ends early without a message.
- As agreed, there is no installer, database, scan of a music folder, settings page or account.

## Sources of music

`melofy-provider-api` holds the contract: what a source can do, a handle to open a song, and a closed list of errors. 41 tests pass. They cover the shared contract test for three sources, paths that try to leave the folder, broken connections, expired addresses, hostile answers, and secrets that must not show in messages. The names of the OpenSubsonic calls must still be checked against the public specification before a real server is used.

## Tests

| Part | Tests, all passing |
|---|---|
| Engine | 75 |
| Queue and session | 16 |
| Sources and network | 41 |
| Window logic | 17 |
| Generated library | 23 |
| Windows adapters | 3 |
| Tool for test files | 13 |

188 in all: one new for the rhythm of the lyrics, two gone with the code that changed the Windows font. Two more in the generated library run only on request: one writes the demo songs, one prints how long covers take.

## Build it again

A Rust tool chain for `x86_64-pc-windows-gnu` with gcc and cmake is needed.

```powershell
cargo build --release -p melofy-window -p melofy-play
```

The format tests need generated files: `cargo run --release -p melofy-lab -- media FOLDER`, then set `MELOFY_MEDIA` to that folder.

# Melofy Desktop: implementation brief for Phase 1

> **Historical.** The task for Phase 1, which is closed. `NOTES.md` is now [DECISIONS.md](DECISIONS.md). `../Melofy-Desktop/` meant a separate research folder, not this repository.

Approved by the owner on 27 December 2026. **Phase 1 is a prototyping phase, not the development of the full application.** It ends with a review.

Melofy Desktop is a new, light Windows player for music people own or host themselves. Core requirements: performance, design quality, maintainability.

## Read first

1. [LICENSING.md](../LICENSING.md): independence rules. They apply before anything else.
2. This brief.
3. [Creative direction](creative-direction.md), including the pictures in `docs/concept`.
4. [Architecture](architecture-plan.md), [modules](modules.md), [providers](providers.md), [data and state](data-and-state.md).
5. [Framework evaluation and gate](framework-and-libraries.md), [performance targets](performance-targets.md).

If documents disagree, this brief wins.

## Deliverables

| # | Deliverable | Result |
|---|---|---|
| 1 | **Playback prototype** | A small program that plays files through our own engine, and a test report |
| 2 | **Main-window prototype** | A program showing Stage and Collection, with a compact window |
| 3 | **Lyrics prototype** | The full Stage with word-timed lyrics, in the same program as 2 |
| 4 | **Framework decision** | A report with every value of the gate, and a recommendation |

The owner reviews all four before any production work.

## Scope

**In:** what the four deliverables need. **Out:** installer, updates, settings pages, database, full library scan, accounts, tray, media keys, downloads, Discord, scrobbling, cloud features, and connection to real servers.

## 1. Playback prototype

The engine is a package of its own, `melofy-engine`. **It must not know the interface, the network or any provider.** CI-like check: its dependency tree contains no interface package.

Proposed design: a decode thread with two decks fills a ring buffer, and the audio callback only copies. This is a **hypothesis to test**, not a fixed decision.

| Validate | Pass |
|---|---|
| **Gapless** | A continuous signal cut into two files comes out identical to the uncut signal, sample by sample, for WAV and FLAC. For MP3, AAC, Vorbis and Opus: correct number of samples and no click, using the padding data in the file |
| **Seeking** | Lands on the requested sample for WAV and FLAC. Report the error for the others. No old sound after a seek. Time within the targets |
| **Queue changes** | The prepared next song is replaced when the queue changes, also in the last second of a song. Skip, previous, end of queue, repeat, and 1,000 random commands without a hang |
| **Formats** | WAV, FLAC, ALAC, MP3, AAC in M4A, Ogg Vorbis, Opus; mono and stereo; 44.1, 48 and 96 kHz; 16 and 24 bit; a change of rate between two songs |
| **Error recovery** | Missing file, cut-off file, damaged data in the middle, wrong extension, empty file, very slow source, source that fails and returns, output device lost. The player explains the reason, goes on with the next song, and never hangs or crashes |
| **Callback rule** | No allocation and no lock in the callback, shown by a test |
| **Endurance** | A shortened run with many song changes; memory stays level |

- Render tests write into memory and need no sound card. They are the main evidence.
- The device test uses the real output **at zero or barely audible volume**. Unplugging a device cannot be done alone, so simulate it and say so.
- State for every format whether it was really tested, with which file, and who encoded it. "Not tested" is a valid result.

End with a recommendation: keep, change or replace the proposed audio architecture.

## 2. Main-window prototype

- Slint 1.19 first. Interface and logic are separate: the window sends commands and receives snapshots, as described in the architecture.
- **Stage:** full-bleed cover, title, artist, progress, transport, volume. It has the three sizes Strip, Column and Full.
- **Collection:** albums as spines, one album opened in place, places as words at the top, sort, search field for the visible list, queue panel.
- Generated library of 50,000 songs and 4,000 albums with invented names and covers, including long titles and titles in Indian, Arabic, Japanese and Korean script.
- Real playback: the window controls the engine of deliverable 1 with a few generated songs. The rest of the library may be silent entries that say so.
- Compact window, and a window from 480×560 up to a large display.
- Keyboard use, visible focus, names for screen readers, reduced motion.

**Design:** follow the creative direction. It must be recognisable as Melofy (brand colours, warm, calm) and must not look like a standard music app or a template. Compare your screenshots with `docs/concept`, criticise them honestly, and improve them. The concept images are a direction, not a pixel template.

## 3. Lyrics prototype

- Original lyrics, written for this purpose, with word times that fit a generated song.
- Word and line timing, no lyrics, very long lines, several scripts.
- Timing follows the engine's audible position. Click on a line to jump; scrolling pauses following.
- Colour fields drift behind the lyrics at 15 frames per second at most, and stop when paused, hidden or with reduced motion.

## Provider contract

Small, but real code, to prove that sources are modular:

- `melofy-provider-api`: capabilities, media handle, closed list of errors.
- Two independent providers: **local files** (only a folder that is passed in) and **OpenSubsonic**, tested only against a small fake server on `127.0.0.1` in the tests.
- One shared contract test for both. A third, invented provider in the tests shows that nothing else has to change.
- OpenSubsonic: follow the public specification. Prefer API keys. No real server and no real sign-in.

## 4. Framework decision

Measured so far with two very simple windows, median of three runs:

| | Slint 1.19.1 | egui 0.38.1 |
|---|---|---|
| Private memory, 4 updates per second | 83 MB | 67 MB |
| Processor, 4 updates per second, share of one core | 1.1% | 1.1% |
| Frames drawn per second, 4 requested | 4 | 4 |
| Processor, every frame (about 181 per second) | 27% | 27% |
| Program size | 15.7 MB | 7.6 MB |

Measure the real prototype against all twelve conditions of [the gate](framework-and-libraries.md#the-gate). Give the value, the number of runs, the range and pass or fail. If a condition cannot be tested, write "not tested" and why.

**If Slint misses condition 1, 2 or 5 after one round of improvement, stop and report before building the egui version.** The owner then decides whether the comparison is worth it.

Known risk: a report says that a custom drawing hook makes Slint's FemtoVG renderer rebuild its pipelines on each frame ([issue 12030](https://github.com/slint-ui/slint/issues/12030)).

## Security rules

- Files and server answers are untrusted: limits for size and time, strict parsing, no panics.
- Never disable TLS checks. Plain HTTP only to local addresses.
- No secrets in files or logs. No telemetry, and no network use except the fake server on this computer.
- Never run downloaded programs.
- Never scan the user's music, documents or other folders.

## Working rules

- Everything stays in this folder. Do not touch Melofy Android, the Melofy website or `../Melofy-Desktop/`.
- Rust workspace: `crates/` for packages, `apps/` for programs, `reports/` for results and pictures, `NOTES.md` for decisions, sources and open questions.
- Prototype quality still means: readable, tested engine, no dead code. Mark shortcuts clearly.
- Do not invent measurements. Separate facts, assumptions and things not tested.
- Do not commit, publish or push anything.
- Test windows may appear for a short time. Never play audible sound without being asked.

## Computer and tools

### Test computer

| Part | Value |
|---|---|
| Processor | AMD Ryzen 5 4600H, 6 cores, 12 threads |
| Memory | 16 GB |
| Graphics | NVIDIA GeForce GTX 1650 and AMD Radeon integrated |
| Displays | 2560×1440 at 180 Hz, 1920×1080 at 144 Hz |
| System | Windows 11 Home, build 26300 |

- `tools/measure.ps1` measures one program: start, memory, processor, threads. Run it with nothing else working. `tools/encode-aac.ps1` encodes WAV files to AAC with Windows' own encoder.
- A portable Rust 1.101 with the GNU tool chain (gcc, cmake) is available; its path is given at the start of the work. Nothing needs to be installed.
- Programs built with it may need `libstdc++-6.dll`, `libgcc_s_seh-1.dll` and `libwinpthread-1.dll` from the tool chain next to them.
- Long builds run in the background with at most 8 jobs.

## Finished when

- The three prototypes run from one documented command each.
- All engine and provider tests pass, and the reports show the numbers.
- `reports/README.md` leads the owner through everything in five minutes: what to start, what to look at, what was decided, what is missing.
- The licence listing shows no forbidden licence.

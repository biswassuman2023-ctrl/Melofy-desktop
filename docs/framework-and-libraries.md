# 02. Framework and library evaluation

**Status: proposal for review.** Versions and licences were checked on 27 December 2026. Each claim carries one of these labels where the difference matters:

- **Checked**: read in an official source or registry during this study.
- **Reported**: found in community sources; not confirmed.
- **Judgement**: experience-based assessment, to be tested.

## Result in short

| Area | Recommendation | Confidence |
|---|---|---|
| Interface | Slint, if it passes [the gate](#the-gate) | Low to medium; the first measurements show no speed advantage |
| Decoding | Symphonia, plus an Opus decoder | High |
| Output | cpal over WASAPI | High |
| Mixing and effects | Own small engine | Medium |
| Database | SQLite through rusqlite | High |
| Network | reqwest on a two-worker tokio runtime | High |
| Windows features | `windows` crate behind own adapters | High |
| Installer and updates | Velopack | Medium |

The interface framework is the only choice with real doubt, so it is tested first and kept apart from the core.

## Interface frameworks

### Criteria

| # | Criterion | Why it matters for Melofy |
|---|---|---|
| 1 | Draws only what changed | A music player is open all day and mostly still |
| 2 | Memory and start-up time | Central promise of the product |
| 3 | Freedom of design | Full-size covers, own type, own controls, a background effect |
| 4 | Text quality | Song titles come in every script; lyrics are large text |
| 5 | Accessibility | Screen reader, keyboard, contrast |
| 6 | Windows behaviour | Snap Layouts, scaling, several monitors |
| 7 | Stability | The interface must survive years of upgrades |
| 8 | Licence | Must allow open or closed source; undecided so far |
| 9 | Works with a Rust core | See [decision 1](technology-decisions.md#1-programming-language) |

### Comparison

Ratings are judgement unless a note follows. **+** good, **o** acceptable or uncertain, **−** weak.

| Framework | Redraw | Memory | Design | Text | Access. | Windows | Stable | Licence | Rust core |
|---|---|---|---|---|---|---|---|---|---|
| **Slint** 1.19 | o | o | + | o | o | o | + | o | + |
| **egui** 0.38 | o | + | o | − | o | o | o | + | + |
| **GPUI** 0.3 | + | + | + | + | − | o | − | + | + |
| **Iced** 0.14 | o | + | + | o | − | o | − | + | + |
| **WinUI 3** | + | o | o | + | + | + | + | + | o |
| **Avalonia** | + | o | + | + | o | + | + | + | o |
| **Compose Multiplatform** | + | − | + | + | o | o | + | + | o |
| **Flutter** | + | o | + | + | o | o | + | + | o |
| **Tauri / WebView2** | + | − | + | + | + | o | + | + | + |
| **Qt** 6 | + | o | + | + | + | + | + | − | o |

### Notes on each

**Slint** (checked: 1.19.1; GPL-3.0, royalty-free or commercial licence)

- A retained interface in its own small language, compiled into the program. The 1.x interface is stable.
- The royalty-free licence covers desktop apps if Melofy shows an "About Slint" element or a web badge.
- An official example draws an OpenGL effect beneath the interface, which is what the Melofy atmosphere needs.
- **Known problem:** an [open report](https://github.com/slint-ui/slint/issues/12030) says that registering such a drawing hook makes the FemtoVG renderer rebuild its pipelines on every frame, with a very large cost. The prototype must test this with both FemtoVG and Skia.
- **Known gap:** variable fonts can be selected by weight and italic, but no control over other axes such as *width* was found in the released version. A [proposal exists in a fork](https://github.com/jethac/slint/pull/20). Melofy should therefore plan with separate condensed font files.
- Not verified: quality of screen-reader support for long lists, Snap Layouts with a custom title area, right-to-left text.

**egui** (checked: 0.38.1; MIT or Apache-2.0)

- Fast to start with and proven in a player of this size.
- Rebuilds the layout on each frame. On the simple probe below this cost nothing extra; on large, complex screens it is expected to grow. Low consumption depends on careful control of the frame rate.
- Limited complex text. Its versions change the interface regularly.

**GPUI** (checked: 0.3.0, Apache-2.0)

- Made for the Zed editor; excellent text and drawing speed. A component kit (GPUI Kit) states support for Windows.
- A young public release. Breaking changes are likely, and accessibility was not confirmed.
- **The best Rust alternative** if Slint fails on design or drawing.

**Iced** (checked: 0.14.0, MIT)

- Clear architecture that fits the command and snapshot idea.
- The project describes itself as experimental.

**WinUI 3 with .NET**

- The most native result: system controls, accessibility, input methods.
- Native compilation has been supported since [Windows App SDK 1.6](https://learn.microsoft.com/en-us/windows/apps/windows-app-sdk/release-notes/windows-app-sdk-1-6) (checked). Program sizes of 6 to 19 MB plus a runtime are reported for small apps.
- Windows only. A heavily customised design works against the toolkit. A bridge to the Rust core is needed.
- **The best alternative if accessibility or Windows behaviour fails in Slint.**

**Avalonia**: mature, portable, flexible design. Needs the .NET runtime or native compilation, plus a bridge to the core. A sound choice for a team that already knows C#.

**Compose Multiplatform**

- Its main attraction is a common language with Melofy Android, *if* that app uses Kotlin. This is unknown, since the project was not opened.
- Runs on a Java virtual machine. Community reports, most of them old, mention about 100 to 180 MB for nearly empty windows ([example](https://slack-chats.kotlinlang.org/t/519199/why-does-an-empty-desktop-compose-app-just-showing-an-empty-)). No current official figure was found.

**Flutter**: strong design freedom and tools. Brings its own engine and the Dart runtime. Desktop features mostly depend on plug-ins.

**Tauri / WebView2**: the largest choice of design tools and good accessibility. The browser engine runs in several processes, and their memory counts as Melofy's in the eyes of the user. This conflicts with the central promise.

**Qt**: technically the most complete. The LGPL and commercial terms, the size of the libraries and the C++ bridge make it a poor match for a small team.

### Framework probes

Two small throwaway programs with the same content (a side list, 5,000 rows, a large cover, a progress line) were built and measured on this computer. They do not represent a finished app.

Median of three runs, window 1100×720, NVIDIA graphics, 180 Hz display. Processor use is a share of one core.

| | Slint 1.19.1, FemtoVG | egui 0.38.1, OpenGL |
|---|---|---|
| Private memory, still | 81 MB | 66 MB |
| Private memory, moving line | 84 MB | 68 MB |
| Processor, still | 0.1% | 0.5% |
| Processor, line moved 4 times per second | 1.1% (0.4 to 1.2%) | 1.1% (0.9 to 1.1%) |
| Private memory, line moved 4 times per second | 83 MB | 67 MB |
| **Frames drawn per second, 4 updates requested** | **4** | **4** |
| **Frames drawn per second, every frame** | **181** | **181 to 182** |
| Processor, line moved on every frame (about 180 per second) | 27% | 27% |
| Start to visible window | 378 to 392 ms | 322 to 351 ms |
| Executable | 15.7 MB | 7.6 MB |

An earlier round with the same programs gave 0% for both when still. One of its Slint runs with a moving line reached 54%; the others were between 28 and 34%.

**What this shows**

1. **The number of frames matters far more than the framework.** Four frames per second cost about 1% of a core, and 180 cost 27%, in both.
2. **Slint's retained model brought no measurable saving here.** The screen is simple; the advantage may appear on complex screens, but that is an assumption until the prototype.
3. **Slint needs about 15 MB more memory** and a larger program. With a target of 90 MB for an idle Melofy, that is a relevant amount.
4. Speed is therefore **not a reason to prefer Slint**. What remains is its stable 1.x interface, the declarative description of the interface, and its separation from the logic.

Frame counts come from separate 8-second runs, one per program and mode, after the first second. Each program drew exactly the frames it was asked for: no hidden extra work in either.

### Recommendation after the comparison

**Build the Phase 1 interface prototype in Slint, and keep egui as the measured fallback.** Final confirmation depends on [the gate](#the-gate), with real screens.

- At the planned four updates per second, processor use and frame counts are equal. They do not decide.
- egui is clearly lighter in memory (16 MB less) and in program size (half). This counts **against** Slint.
- Slint is still preferred for reasons that were *not* measured: a stable interface between versions, a declarative description of the screens that is easier to maintain, and stronger separation from the logic. These are judgements.
- **Memory decides.** If the Slint prototype misses 110 MB when idle, egui is built and measured with the same screens.

**Limits:** one computer and one graphics driver, 20 seconds per run, no scrolling, no complex text, and different default fonts. Raw data: first round, second round.

## The gate

The prototype of Phase 1a decides about the framework. It contains three screens: the album list with an open album, the Stage with full lyrics, and the compact window. It is measured on the computer described in the [benchmark report](phase-1-brief.md#test-computer) in a release build, with five runs per value. If a threshold here differs from [benchmarks/02](performance-targets.md), the stricter one applies.

| # | Condition | Pass |
|---|---|---|
| 1 | Start to a usable window, warm, median | 600 ms or less |
| 2 | Private memory, idle, 50,000-row library, one 1,000-pixel cover | 110 MB or less |
| 3 | Frames drawn in 30 s while nothing moves | 0 |
| 4 | CPU while idle, average over 60 s | 0.2 % of one core or less |
| 5 | CPU with a progress line updated four times per second | 2 % of one core or less |
| 6 | CPU with the atmosphere at 30 frames per second, twice the planned rate | 8 % of one core or less |
| 7 | Fast scrolling through 50,000 rows | 99 % of frames within 16.7 ms |
| 8 | Word-by-word lyrics at 60 frames per second | 99 % of frames within 16.7 ms |
| 9 | Memory after opening and closing each screen 100 times | At most 5 MB above the start |
| 10 | Text samples in Latin, Devanagari, Bengali, Tamil, Arabic, Japanese, Korean, emoji | All shaped correctly, no missing characters |
| 11 | Narrator reads the transport controls, the list position and the selected row | Works without the pointer |
| 12 | Snap Layouts, resizing, change between monitors with 100 % and 150 % scale | Works without visual errors |

These numbers are proposals, not predictions. Nobody has built the prototype yet. The probes suggest that 1, 4 and 5 are reachable, and that **2 is the tightest**: Slint used 81 MB with a very simple window.

**How to decide**

| Result | Action |
|---|---|
| All pass | Slint is confirmed |
| 1 to 9: up to two values miss by less than 25 % | One round of improvement, then measure again |
| 6 fails because of the drawing hook | Try the Skia renderer, then a pre-rendered image that is updated slowly. The atmosphere is optional; the rest is not |
| 1, 2 or 5 fails | Build the same three screens in **egui** and measure. It was the lighter one in the probes |
| 10, 7 or 8 fails | Build the same three screens in **GPUI** and measure |
| 11 or 12 fails without a known fix | Build the same three screens in **WinUI 3** and measure |
| The alternatives fail as well | Reopen the decision with the measurements at hand |

Only the packages `ui` and `app` are lost in such a change. The core, engine and library stay as they are.

## Audio libraries

| Task | Candidates | Choice | Reason |
|---|---|---|---|
| Decoding | **Symphonia** 0.6 (MPL-2.0), FFmpeg, Media Foundation | Symphonia | Memory-safe, all required formats except Opus. FFmpeg is broader but is a large C library with licence variants. Media Foundation is free of codec questions but differs between Windows versions |
| Opus | libopus binding, `rusty-opus` | Test both | Symphonia has no built-in Opus decoder (checked) |
| HE-AAC | Media Foundation, fdk-aac | Later | Symphonia decodes AAC-LC only (checked); some radio streams use HE-AAC |
| Output | **cpal** 0.18 (Apache-2.0), WASAPI directly | cpal | Portable. Can be replaced behind one interface if exclusive mode needs direct access |
| Playback layer | rodio, kira, own | Own | Exact joins and a ring buffer are the heart of the player |
| Resampling | **rubato**, SoXR | rubato | Rust, good quality |
| Loudness | **ebur128** crate, own | Library | A published standard with test files. Licence to be confirmed before use |
| Tags | **lofty** | lofty | Reads all planned formats |

The AAC patent question in [LICENSING.md](../LICENSING.md) may move AAC decoding to Media Foundation. The engine's opener therefore treats decoders as replaceable parts.

## Data

| Candidate | For | Against | Verdict |
|---|---|---|---|
| **SQLite** with rusqlite | One file, transactions, full-text search, decades of tests | Queries are plain text | **Use** |
| SQLite with sqlx | Queries checked at build time | Async layer without a benefit for a local file | No |
| redb, sled | Pure Rust | No queries or search | No |
| DuckDB | Excellent analysis | Large; made for other tasks | No |

## Network

| Task | Choice | Alternative |
|---|---|---|
| HTTP | reqwest with the system's TLS | ureq: smaller, blocking. Reasonable if the prototype shows that tokio costs too much |
| Async runtime | tokio, two workers, inside `net` and `providers` only | |
| Local discovery | None in the first version | mdns-sd, for pairing with a phone |

## Desktop integration

| Task | Choice | Reason |
|---|---|---|
| Media controls, notifications, taskbar | `windows` crate directly | No fork and no additional layer |
| Tray | Slint's own tray (added in 1.17, checked), else `tray-icon` | Fewer dependencies |
| Global shortcuts | `global-hotkey` | Small, solved problem |
| Secrets | `keyring` | Uses Credential Manager |
| File watching | `notify` | Common choice; a full comparison at start covers missed events |

## Packaging

| Candidate | For | Against | Verdict |
|---|---|---|---|
| **Velopack** | MIT, Rust core, delta updates, installer and portable version (checked) | Young; one main vendor | **Use** for direct downloads |
| MSIX in the Microsoft Store | Signed by Microsoft, automatic updates | Store rules and review | Second channel |
| Inno Setup | Very mature | Needs a self-made updater. Commercial users are asked to buy a licence (checked) | Fallback |
| WiX / MSI | Company networks | Complex; no updates | No |

## What was not verified

- Current memory use of Avalonia, Flutter, WinUI 3 and Qt with comparable content. No measurements were made, and no reliable current figures were found.
- Accessibility in GPUI and Iced.
- Behaviour of any framework on ARM64.
- Terms and price of a code-signing certificate for an individual in India.

## Sources

- [Slint: OpenGL underlay example](https://github.com/slint-ui/slint/tree/master/examples/opengl_underlay), [font handling](https://docs.slint.dev/latest/docs/slint/guide/development/fonts/), [licences](https://slint.dev/pricing)
- [Slint issue 12030](https://github.com/slint-ui/slint/issues/12030)
- [Windows App SDK 1.6 release notes](https://learn.microsoft.com/en-us/windows/apps/windows-app-sdk/release-notes/windows-app-sdk-1-6)
- Crate versions and licences: [crates.io](https://crates.io)
- [Velopack](https://github.com/velopack/velopack), [Inno Setup](https://jrsoftware.org/isinfo.php)

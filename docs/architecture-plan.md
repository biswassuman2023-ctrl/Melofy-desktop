# 04. Melofy Desktop proposed architecture

**Status: approved as the target.** What is built today: [ARCHITECTURE.md](ARCHITECTURE.md). The phases named in this document are the original plan and are **replaced by the [roadmap](ROADMAP.md)**.

## Blueprint at a glance

| # | Topic | Proposal | Detail |
|---|---|---|---|
| 1 | Programming language | Rust | [decisions/01](technology-decisions.md) |
| 2 | Desktop framework | Slint, confirmed or replaced by a prototype test | [02](framework-and-libraries.md) |
| 3 | Audio engine | Own engine: Symphonia decoding, ring buffer, cpal output | [below](#audio-engine) |
| 4 | UI rendering approach | Retained interface; GPU background layer; draw only on change | [below](#rendering) |
| 5 | Application architecture | Headless core and a thin interface, joined by commands and snapshots | [below](#the-main-idea) |
| 6 | Module boundaries | Ten packages with enforced direction | [05](modules.md) |
| 7 | Music sources | Provider interface; local files and OpenSubsonic in version 1 | [06](music-sources.md) |
| 8 | State management | Core owns the truth; interface receives snapshots | [07](data-and-state.md) |
| 9 | Storage | SQLite, one writer thread | [07](data-and-state.md) |
| 10 | Caching | One cache service with a budget per kind | [07](data-and-state.md#caching) |
| 11 | Desktop integrations | Adapters around the core | [below](#desktop-integrations) |
| 12 | Design system | Own tokens and components | [design/06](creative-direction.md) |
| 13 | Security and licensing | Rules and separation policy | [LICENSING.md](../LICENSING.md) |
| 14 | Performance targets | Measured budgets, checked in CI | [benchmarks/02](performance-targets.md) |
| 15 | Testing strategy | [below](#testing-strategy) | |
| 16 | Windows packaging | Velopack, signed, per user | [below](#packaging-and-release) |
| 17 | Cross-platform future | Core portable from day one; Windows ships first | [below](#cross-platform-strategy) |
| 18 | Melofy Android | Shared formats first, local pairing later | [below](#melofy-android) |

## The main idea

Melofy is a **headless music player with a window attached**. The core can search, queue and play without any interface. The window, the tray, the media keys and the tests are all clients of the same core.

```mermaid
flowchart TB
  subgraph Clients
    UI[Window]
    SMTC[Windows media controls]
    TRAY[Tray and shortcuts]
    TEST[Test driver]
  end
  subgraph Core
    APP[Application services]
    SES[Playback session]
    LIB[Library]
    PROV[Providers]
  end
  subgraph Engine
    DEC[Decode thread]
    RING[(Ring buffer)]
    CB[Audio callback]
  end
  DB[(SQLite)]
  Clients -- commands --> APP
  APP -- snapshots --> Clients
  APP --> SES & LIB
  SES --> PROV
  SES --> DEC --> RING --> CB
  LIB --> DB
```

Three properties follow:

1. **Closing or hiding the window costs nothing in playback.** Media keys do not pass through the interface.
2. **The interface framework can be replaced.** It holds no business rules. This limits the risk of the framework decision.
3. **Almost everything can be tested without a window.**

## Commands and snapshots

- A **command** states an intention: `PlayRecording`, `Seek`, `AddFolder`.
- A **snapshot** is an immutable, versioned view of one area: player, queue, library page, settings.
- The core publishes a new snapshot only when something changed. The interface compares version numbers and updates only the affected part.
- Position is **not** a stream of events. The snapshot contains "position P at time T, speed S", and the interface calculates the current value when it needs to draw.

This last point removes the most common reason for constant redrawing in music players.

## Threads

| Thread | Work | Rule |
|---|---|---|
| Interface | Input, layout, drawing | Never touches disk or network |
| Core | Commands, session state | Short tasks only |
| Database writer | All writes, in transactions | Readers use separate connections |
| Decode | Decoding, effects, filling the ring buffer | May wait |
| Audio callback | Copies samples | **No allocation, no lock, no input or output** |
| Async runtime, 2 workers | Network | |
| Work pool, low priority | Scanning, artwork, loudness analysis | Pauses on battery saver and during full-screen games |

## Audio engine

```mermaid
flowchart LR
  A[Deck A: open, decode, trim] --> J[Join: gapless or crossfade]
  B[Deck B: open, decode, trim] --> J
  J --> R[Resample to device rate]
  R --> E[Loudness gain, EQ]
  E --> L[Limiter]
  L --> Q[(Ring buffer, ~250 ms)]
  Q --> C[Callback: copy, volume ramp]
  C --> D[Device]
```

| Decision | Reason |
|---|---|
| **Push model:** a decode thread fills a ring buffer | A slow disk or server cannot make the callback wait. About 250 ms of 48 kHz stereo float audio is only 94 KB |
| **Two decks from the start** | Gapless is a crossfade of length zero, sample-accurate. One mechanism serves both |
| **Volume and pause ramps in the callback** | They respond at once, in spite of the buffer |
| **Seek clears the ring buffer behind a short fade** | No old audio after a seek |
| **Loudness is measured by us** (EBU R128, stored in the database), or read from ReplayGain tags | Works for every source |
| **Position counts frames that the callback has consumed**, minus device delay | Correct lyrics timing, including Bluetooth |
| **Effects run at the device rate in 32-bit float** | One place for changes in format |

Order of effects: loudness gain, equaliser, crossfeed (later), limiter, volume.

Device behaviour:

- Follow the Windows default device unless the user chose one.
- If a device disappears, pause when it was a headphone, and continue on the default device otherwise. This avoids sudden sound from speakers.
- Close the device after a short silence, so that Windows can sleep.
- Exclusive mode is a later option for local lossless files.

## Rendering

| Layer | Contents | Redrawn |
|---|---|---|
| 1. Atmosphere | Colour fields from the current cover | Only while visible, at reduced rate, stops when paused |
| 2. Interface | Text, lists, controls | On change only |
| 3. Lyrics | Active lines | At display rate, only while visible |

- If nothing moves, **zero frames** are drawn.
- "Reduce motion" in Windows is respected, and there is a separate setting.
- When the window is covered, minimised or hidden, all layers stop.
- Long lists create rows only for the visible part.

## Playback session

The session is a state machine with a single owner.

```mermaid
stateDiagram-v2
  [*] --> Idle
  Idle --> Resolving: play
  Resolving --> Buffering: media handle found
  Resolving --> Failed: no usable reference
  Buffering --> Playing: enough audio
  Playing --> Buffering: buffer empty
  Playing --> Paused: pause
  Paused --> Playing: play
  Playing --> Resolving: next, not prepared
  Playing --> Playing: next, prepared (gapless)
  Failed --> Resolving: skip or retry
```

- Every resolve carries a ticket number. Answers with an old ticket are dropped.
- "Prepared next" is part of the state, so that changing the queue always invalidates it.
- Impossible combinations, such as paused and buffering without a song, cannot be expressed.

## Desktop integrations

Each is an adapter with two jobs: turn system events into commands, and snapshots into system calls.

| Adapter | First version | Default |
|---|---|---|
| Media controls (WinRT) | Phase 1 | On |
| Media keys | Through media controls | On |
| Taskbar buttons and progress | Phase 3 | On |
| File associations and "Open with" | Phase 2 | Asked at install |
| Drag and drop of files and folders | Phase 2 | On |
| Tray | Phase 3 | Off, offered at first close |
| Compact window | Phase 3 | – |
| Global shortcuts | Phase 4 | Off |
| Notifications | Phase 4 | Off |
| Discord, scrobbling | Phase 4 | Off |

## Testing strategy

| Level | What | How |
|---|---|---|
| Unit | Queue rules, matching, parsing, state machine | Plain tests |
| Property | Queue and shuffle never lose or repeat entries | Generated sequences of commands |
| **Signal** | Gapless joins, fades, seek accuracy, loudness | Render to memory and compare samples. Needs no sound card |
| Real-time | Callback never allocates or locks | A test allocator that fails the test |
| Provider contract | All providers behave the same | One shared suite, recorded answers, a faulty fake server |
| Fuzz | Tags, lyrics, playlists, server answers | Nightly |
| Database | Every migration from every released version | Stored sample databases |
| Interface | Screens in fixed states | Scripted driver with screenshots, compared to approved images |
| Accessibility | Names, order, contrast | Automated checks and a manual pass with Narrator |
| Performance | Budgets in [benchmarks/02](performance-targets.md) | Same script as this study, on one fixed computer |
| Endurance | 8 hours, 200 song changes | Weekly; memory must stay level |

## Packaging and release

| Topic | Proposal |
|---|---|
| Installer | Velopack: per user, no administrator rights, small delta updates, MIT licence |
| Portable | Zip with a marker file; data next to the program |
| Store | MSIX in the Microsoft Store as a second channel. Microsoft signs Store packages, which avoids buying a certificate |
| Signing | Necessary for direct downloads; otherwise SmartScreen warns users. Azure Artifact Signing is the first option to check. **Whether it is available to individuals in India was not confirmed** |
| Update integrity | Signed packages plus a signed feed |
| Channels | Stable and preview |
| Architectures | x64 first, ARM64 when a test device exists |
| Crash reports | Local file; the user may choose to send it. No telemetry |
| Debug symbols | Stored for every release |

## Cross-platform strategy

- The core contains no Windows types. Platform code sits in one package behind interfaces.
- CI compiles and tests the core on Linux from the first week, which costs little and prevents accidental ties to Windows.
- Shipping on other systems is a later product decision. Linux is likely to be cheaper than macOS, which needs signing and notarisation by Apple.

## Melofy Android

**The Android project was not opened,** as instructed. Its language, data model and music sources are therefore unknown here, and the plan must be checked against them.

| Step | What | Needs a server? |
|---|---|---|
| 1. Shared formats | A documented file for playlists, likes and history that both apps read and write | No |
| 2. Shared server | If both apps use the same OpenSubsonic server, playlists and likes are in sync already | User's own |
| 3. Local pairing | QR code, then an encrypted connection in the home network: remote control, handover of the queue, sync | No |
| 4. Cloud sync | Accounts | Yes, with costs and privacy duties |

To keep these steps possible, desktop data has them in mind from the start: stable IDs, change timestamps, and deletion markers. See [07](data-and-state.md#ready-for-synchronisation).

Sharing code (the Rust core on Android) is technically possible, but it is not recommended until both apps have proven that they need the same logic.

## Implementation roadmap

Each phase ends with a review. **Phase 1a is approved, as prototypes only.** Phase 1b and everything after it need a separate approval.

Changed on 27 December 2026: OpenSubsonic belongs to version 1 and moves from phase 4 to phase 2. The provider contract is tested in phase 1a.

| Phase | Goal | Contents | Finished when |
|---|---|---|---|
| **1a. Proof** | Test the riskiest assumptions | Interface prototype (main window, lyrics, compact window), audio engine prototype (gapless, seeking, queue changes, formats, error recovery), provider contract tried with local files and a simulated OpenSubsonic server | Framework meets the gate in [02](framework-and-libraries.md#the-gate); the signal test passes |
| **1b. Walking skeleton** | A thin but complete path | Repository, CI, one folder, a song list, play, pause, seek, media controls, signed installer | A stranger can install it and play a file |
| **2. Real library** | A player for daily use | Scanner, tags, albums, artists, search, playlists, queue, EQ, loudness, `.lrc` lyrics, OpenSubsonic servers | 50,000 tracks within the budgets |
| **3. Identity** | It feels like Melofy | Stage, atmosphere, word lyrics, compact window, command palette, tray | Design review and accessibility pass |
| **4. Reach** | Beyond this PC | Downloads from servers, scrobbling, LRCLIB, imports, more languages | Works offline and online without surprises |
| **5. Together** | Melofy on several devices | Pairing with Android, listening recap; perhaps listening together | Separate decision |

## Main risks

| Risk | Likelihood | Effect | Response |
|---|---|---|---|
| No legal source for mainstream streaming | Certain | Replaced on 28 December 2026: YouTube Music is played through an undocumented interface | State the limits openly: [STREAMING.md](STREAMING.md) |
| The interface framework cannot reach the design | Medium | Delay | Prototype first; the core is independent of it |
| Own audio engine takes longer than planned | Medium | Delay | Small scope in Phase 1; signal tests |
| Certificate not available or expensive | Medium | Warnings at install | Microsoft Store channel |
| Lyrics without licence | Medium | Legal | User's own files first; legal check before LRCLIB |

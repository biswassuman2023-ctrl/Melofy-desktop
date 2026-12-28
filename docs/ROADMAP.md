# Melofy Desktop roadmap

**Status: approved by the owner on 28 December 2026.** Phase 2 is built and waits for the owner's review. This is the primary roadmap; it replaces every earlier list of phases and milestones, including the one in [architecture-plan.md](architecture-plan.md).

Melofy Desktop is a light, polished Windows player for music that people own or host themselves. This roadmap leads from the working program of today to a public version 1.0.

## Rules

1. **One phase is one complete part of the product.** It ends with something the owner can open, use and judge.
2. **Phases run one after another.** The next begins when the acceptance criteria are met *and* the owner has reviewed the result.
3. **Phases are plain numbers.** Task lists inside a phase are working notes and never become phases.
4. **No dead controls.** `melofy.exe` shows only what works. Screens designed ahead of their function live in the demo program until their phase connects them.
5. **Settings arrive with their feature.** Phase 2 builds the settings place and its storage; each later phase adds its own group.
6. **Tests accompany the work.** Every change runs the automated tests, every phase ends with short functional checks, and limits go to [KNOWN_ISSUES.md](KNOWN_ISSUES.md). Long runs, slower computers and wide hardware checks belong to Phase 9. No phase needs an idle computer or half-hour measurements.

## Overview

| Phase | Title | What the owner has at the end |
|---|---|---|
| 1 | Prototypes and foundation | **Closed on 28 December 2026.** [Reports](../reports/README.md) |
| [2](#phase-2-ui-and-design-system) | UI and design system | A complete, consistent Melofy look for every screen, dark and light |
| [3](#phase-3-music-library-metadata-and-search) | Music library, metadata and search | A library that keeps itself correct, in which everything is found |
| [4](#phase-4-playback-and-audio-engine) | Playback and audio engine | Finished sound: loudness, equaliser, crossfade, devices |
| [5](#phase-5-queue-playlists-and-personal-collection) | Queue, playlists and personal collection | Playlists, favourites, history, and a queue that is never lost |
| [6](#phase-6-lyrics) | Lyrics | The finished lyrics experience, with lower processor use |
| [7](#phase-7-windows-integration) | Windows integration | Media keys, tray, "Open with", accessibility. **A complete local player** |
| [8](#phase-8-music-servers-opensubsonic) | Music servers (OpenSubsonic) | The user's own server beside the local files |
| [9](#phase-9-quality-performance-and-security) | Quality, performance and security | Evidence that Melofy is stable, fast and safe. No new functions |
| [10](#phase-10-packaging-and-public-release) | Packaging and public release | Version 1.0, installable and updatable |

```mermaid
flowchart LR
  P2[2 UI and design] --> P3[3 Library] --> P5[5 Playlists]
  P2 --> P4[4 Playback] --> P5
  P4 --> P6[6 Lyrics]
  P5 --> P7[7 Windows]
  P3 --> P8[8 Servers]
  P5 --> P8
  P6 --> P8
  P7 & P8 --> P9[9 Quality] --> P10[10 Release]
```

Arrows are real technical dependencies. The numbers are the working order.

### Why this order

- **Design first.** Every later phase adds screens. With finished components they are built once, not restyled later. The demo library already supplies data for screens whose function comes later.
- **Library before playlists.** A playlist must survive a renamed file. Today such a file counts as a new song, so lasting identity comes first.
- **Playback before queue and lyrics.** Crossfade and device changes decide what "current song" and "position" mean.
- **Windows before servers.** After Phase 7, Melofy is a complete product for local music that can be used daily. Servers then extend something finished.
- **Quality and release last,** as gates without new functions.

### Where we start

Already built, and **not to be rebuilt**:

| Area | Exists |
|---|---|
| Window | Stage in three sizes, albums as spines, songs, artists, open album, queue panel, menus, compact window, keyboard use, names for screen readers, reduced motion |
| Library | Folder choice, background scan, SQLite, albums built from tags, covers, spine colours, fast search in the visible list, unplugged disks, damaged files |
| Sound | Own engine: gapless, seeking, seven formats, shuffle and repeat, error recovery, change of output device (simulated) |
| Lyrics | `.lrc` and embedded, by line and by word, click to jump, tied to the display's rhythm |
| Sources | Provider contract, local and OpenSubsonic providers tested against a fake server; not yet connected to the window |
| Quality | 203 automated tests, licence list, measuring tools |

Details: [ARCHITECTURE.md](ARCHITECTURE.md). Gaps: [KNOWN_ISSUES.md](KNOWN_ISSUES.md).

---

## Phase 2: UI and design system

**Objective.** Finish the visual identity and all interface building blocks, and bring every screen of version 1 to its final design.

**Why it is necessary.** The window follows the [approved direction](creative-direction.md), but it grew as a prototype. Light appearance, cover grid, settings place, forms, undo messages and several states are missing. Later phases need these parts.

**Features and functionality**
- Final typography, colours, spacing, icons and motion, in **dark and light** appearance
- Navigation with places and *Back*, which returns to the same position
- Albums as spines **or cover grid**; album, songs with selectable columns, artist, playlists, queue
- One search surface over all places and commands (`Ctrl+K`)
- The existing Melofy brand in the program: star mark, wordmark and Windows icons made from them. No new identity
- A settings place with search, containing what already exists: appearance, motion, music folders, volume behaviour, about
- First start, scanning, empty, error and offline states
- Multiple selection and context menus that follow the same rules everywhere

**Exact scope**

| Group | Finished here |
|---|---|
| Tokens | Colours for both appearances, type scale, spacing, durations, focus style |
| Components | Spine, cover tile, song row, album panel, place tab, sort and column control, text and disc button, switch, slider, equaliser slider, field, folder row, menu, message with undo, progress, scrubber, transport, volume, lyric line, source label. Each in: normal, hover, focus, pressed, selected, playing, disabled, unavailable |
| Layouts | Strip, column and full Stage; draggable edge; 480×560 up to large displays; 100 to 200 % scaling; compact window |
| Screens | All of the above. Playlist editing, equaliser and server screens are designed with demo data only |

**Technical architecture.** `melofy-ui` (Slint files, view logic), `melofy-platform` (Windows' appearance and motion wishes), `melofy-demo` (data for every state). New: a typed settings service in `melofy-core`, stored by `melofy-library`, with default, limits and version for each value.

**Implementation approach.** First a component sheet in the demo program that shows every component in every state. Then screens are rebuilt from those components one at a time, and old variants are removed. Pictures of all scenes are made by the existing test driver and compared with approved ones. The owner sees the component sheet before the screens follow.

**Dependencies.** Phase 1 only.

**Deliverables.** Design system in code; component sheet; every screen in both appearances; settings place; a set of approved reference pictures; `docs/DESIGN.md` with the rules.

**Acceptance criteria**
- Every screen uses only tokens and shared components; no temporary styling remains
- All listed components and states exist and are visible in the sheet
- Text contrast is at least 4.5 in both appearances, also on spines and lyrics
- Everything is reachable by keyboard, with visible focus
- No clipped or overlapping text at the smallest window, at 200 %, and in eight scripts
- Settings survive a restart
- The owner approves the look

**Testing.** *Automated:* picture comparison of all scenes, contrast calculation, settings storage, navigation history. *Manual:* a walk through all screens in both appearances, keyboard only, three window sizes.

**Risks.** Slint cannot select font widths and clips tall scripts, so both need our own handling, as today. A light appearance can weaken the character; the Stage stays dark. Endless polishing: the component list above is the limit.

**Excluded.** Functions behind screens that belong to later phases; user-made themes; other interface languages; lyrics performance; real full screen and tray (7).

**Complete when** the criteria are met, the reference pictures are approved, and new screens can be assembled without new visual decisions.

---

## Phase 3: Music library, metadata and search

**Objective.** A library that stays correct without help and in which any music is found at once.

**Why it is necessary.** Today a renamed file becomes a new song, new files wait for a restart, and only title, artist, album, year, disc and track are used. Playlists, favourites and history need songs with a lasting identity.

**Features and functionality**
- New, changed, moved and removed files are noticed while Melofy runs
- Moved and renamed files stay the same song
- Several artists per song, featured artists, composer, genre, compilations, sort names, original year
- Search over songs, albums, artists, genres and folders at once, with the best matches first
- Filters: genre, decade, format; more sort orders
- Song information, "Show in folder", a list of missing and unreadable files with the reason
- Covers in fixed sizes in a cache of limited size

**Exact scope.** Read-only handling of the seven supported formats in the user's folders; database version 2 with migration; a weekly copy of the database; repair or restore when the database is damaged; interface for all of it with the components of Phase 2.

**Technical architecture.** `melofy-library` (watcher, matching, schema, cache), `melofy-content` (richer tags, search text), `melofy-api` (new details and filters), `melofy-ui`. The schema separates a **recording** (what a person calls the song) from its **track reference** (one file, later one server entry), as described in [providers.md](providers.md). Phase 8 depends on this.

**Implementation approach.** Migration first, with stored example databases. Then identity by a fingerprint of the audio data that ignores tags, computed at low priority. Then watching, with the existing full comparison at start as a safety net. Search stays in memory, which already handles 50,000 songs; ranking is added.

**Dependencies.** Phase 2 for search, filters and settings screens.

**Deliverables.** Self-updating library, database version 2, complete search, problem list, cover cache, updated architecture notes.

**Acceptance criteria**
- A file that is renamed, moved between folders or retagged keeps its identity and arrival date
- A file copied into a folder appears within a few seconds without any action
- An unplugged disk or a failed scan never removes songs
- A database of today is migrated without loss; a damaged one is restored or rebuilt with an explanation
- Search answers within 60 ms per key at 50,000 songs
- Scanning 10,000 songs from an SSD takes at most 120 s, and the window stays usable

**Testing.** *Automated:* moves, renames, duplicates, tag variants, hostile files, migrations, 50,000 generated songs. *Manual:* the owner's real collection, one external disk, one OneDrive folder.

**Risks.** Real tags are messier than generated ones, so the owner's collection is an early test and not the last. Windows can miss file events; the comparison at start covers this. Two identical files must not be merged by mistake.

**Excluded.** Writing tags or renaming files; metadata or covers from the internet; duplicate removal; servers (8); favourites and history (5).

**Complete when** the owner's own collection is shown correctly, and changes on disk need no manual action.

---

## Phase 4: Playback and audio engine

**Objective.** Finished sound quality and dependable playback with real music on real devices.

**Why it is necessary.** The engine is exact in tests with generated files, but real music, real encoders and real devices have hardly been tried. Loudness, equaliser and crossfade are missing.

**Features and functionality**
- Even loudness by song or album, from ReplayGain tags or our own measurement, with a limiter against distortion
- Ten-band equaliser with presets and own settings
- Crossfade of 0 to 12 seconds; albums that belong together stay gapless
- Choice of output device; sensible behaviour when headphones are unplugged or Bluetooth connects
- Continue after sleep; sleep timer; stop after this song
- Clear messages for every playback problem, including shortened Ogg files
- "Sound" settings, and format details of the current song

**Exact scope.** Shared Windows output for stereo and mono. Files with more channels are mixed to stereo. All seven formats, including HE-AAC and AAC from common encoders, or an honest message where decoding is impossible.

**Technical architecture.** `melofy-engine` gets one effects stage at the device rate: loudness, equaliser, limiter, volume ([plan](architecture-plan.md#audio-engine)). Loudness values are stored by `melofy-library`, and measured at low priority. `melofy-core` owns the rules for devices and timers. The rule that the audio callback allocates nothing and never waits stays unchanged.

**Implementation approach.** Collect real-file problems first, since they can change the decoder. Each effect is first checked by calculation in memory, then by listening. The joining of two decks already exists; crossfade extends it.

**Dependencies.** Phase 2 (sliders, settings), Phase 3 (storage, tags for loudness).

**Deliverables.** Complete sound functions, "Sound" settings, a table of tested encoders and devices, a listening report.

**Acceptance criteria**
- Gapless joins stay exact to the sample when all effects are off
- Our loudness passes the [reference signals below](#how-loudness-is-measured) within ±0.1 LU
- Unplugging the active headphones pauses; sound never jumps to the speakers
- No click when seeking, pausing, or changing equaliser or volume
- Every unplayable file gives a reason, and the next song plays
- The owner approves the sound with their own music

<a id="how-loudness-is-measured"></a>
**How loudness is measured**

- *Method:* integrated loudness after ITU-R BS.1770 as used by EBU R 128: K-weighting, blocks of 400 ms with 75 % overlap, an absolute gate at −70 LUFS and a relative gate 10 LU below. Peaks are true peaks, found with at least four times oversampling.
- *What is compared:* the integrated loudness ("I") that Melofy stores for a file, against the expected value. Song loudness covers one file, album loudness all blocks of its songs together.
- *Reference:* the minimum requirements test signals of [EBU Tech 3341](https://tech.ebu.ch/publications/tech3341), Table 1, at 48 kHz. We make the stereo tones ourselves from this description (1000 Hz sine, equal and in phase in both channels, level as peak per channel):

| Case | Signal | Expected |
|---|---|---|
| 1 | 20 s at −23 dBFS | −23.0 ±0.1 LUFS |
| 2 | 20 s at −33 dBFS | −33.0 ±0.1 LUFS |
| 3 | 10 s at −36, 60 s at −23, 10 s at −36 dBFS | −23.0 ±0.1 LUFS |
| 4 | 10 s at −72, 10 s at −36, 60 s at −23, 10 s at −36, 10 s at −72 dBFS | −23.0 ±0.1 LUFS |
| 5 | 20 s at −26, 20.1 s at −20, 20 s at −26 dBFS | −23.0 ±0.1 LUFS |
| 15 to 23 | True-peak signals | Within +0.2 and −0.4 dB of the stated peak |

- Case 6 has five channels and is checked only if we measure before mixing to stereo. Cases 7 and 8 are recorded programmes; they are checked by hand with the EBU's files, which do not enter the repository. Cases 9 to 14 concern live meters, which Melofy does not have.
- Cases 1 to 5 are repeated at 44.1 and 96 kHz, because the filters depend on the rate.
- *Not covered by the 0.1 LU:* values in ReplayGain tags. They were measured by other programs, and Melofy uses them as they are.

**Testing.** *Automated:* comparison by samples, loudness signals, effect response, callback rule, 12,000 random commands. *Manual:* **listening with real music** through speakers, wired and Bluetooth headphones; unplugging during a song; sleep and wake.

**Risks.** AAC decoding has an open patent question ([LICENSING.md](../LICENSING.md#open-legal-points)), so the decoder stays replaceable by the one in Windows. Bluetooth reports delays imprecisely. HE-AAC may be outside the present decoder.

**Excluded.** Exclusive mode, surround output, DSD, plug-in effects, pitch and speed, casting.

**Complete when** all criteria hold on the owner's devices and the listening report is approved.

---

## Phase 5: Queue, playlists and personal collection

**Objective.** Everything that makes the music personal: what plays next, what belongs together, what is loved and what was heard.

**Why it is necessary.** Playlists are an empty place today, and the queue is lost on closing. For daily use this is the largest gap.

**Features and functionality**
- Playlists: create, rename, reorder, add by menu and dragging, remove with undo, own description
- Smart playlists by simple rules, for example genre, year, plays, added
- Favourites for songs, albums and artists
- Queue: reorder, remove, undo, save as playlist, **continue after a restart** with song and position
- History, play counts, "Recently played" and "Most played", a pause for private listening
- Discovery from the user's own data: long not heard, added but never played, more by this artist
- Import and export of M3U8; versioned JSON export of all personal data

**Exact scope.** All interactions for one or many selected songs, by mouse and keyboard, in every list. History stays on this computer and can be erased or turned off.

**Technical architecture.** `melofy-core` (queue rules, undo history, play rules), `melofy-library` (tables for playlists, entries, favourites, plays and queue; unique IDs, order keys, change times as in [data-and-state.md](data-and-state.md)), `melofy-api` (commands and snapshots), `melofy-ui` (Phase 2 screens become live).

**Implementation approach.** Data and commands first, with tests on generated sequences: nothing may be lost or doubled. Then playlists, queue and history on the screens. One undo mechanism serves all of them.

**Dependencies.** Phase 3 (lasting identity), Phase 2 (screens, selection, undo message), Phase 4 (what counts as played, position).

**Deliverables.** Live playlists, favourites, history and discovery; persistent queue; import and export; a documented file format.

**Acceptance criteria**
- After a normal end *or* a crash, queue, song and position return, paused
- Playlists survive renamed files, missing disks and a new scan
- Every removal can be undone
- An exported playlist can be imported again without loss
- A playlist of 10,000 songs scrolls and reorders smoothly
- With history off, nothing is recorded

**Testing.** *Automated:* random command sequences, crash in the middle of a write, migrations, import of damaged files. *Manual:* build, reorder and play playlists for some days of normal use.

**Risks.** Dragging between Stage and Collection needs care in Slint. Smart rules can grow without limit; the set is fixed at the start of the phase.

**Excluded.** Sharing, synchronisation, playlists on servers (8), scrobbling, recommendations from outside.

**Complete when** the owner can use Melofy as their daily player without keeping another program for playlists.

---

## Phase 6: Lyrics

**Objective.** Finish the feature that makes Melofy special: calm, exact, readable lyrics.

**Why it is necessary.** The view is good but costs about 13 % of one processor core instead of 8 %. Only `.lrc` and embedded text are supported, wrong timing cannot be corrected, and 144 Hz was only calculated.

**Features and functionality**
- Word and line timing, plain text, and honest display of what is known
- `.lrc` in its common variants, embedded timed lyrics, TTML
- Correction of the offset per song, kept by Melofy
- A second line for translation or pronunciation, if the file has one
- Text size and alignment; lyrics in the column Stage as well
- A simple tool to add lyrics as text and to set line times by tapping, saved in Melofy or exported as `.lrc`

**Exact scope.** Lyrics from the user's own files and entries. Rendering for 60, 120, 144 and 180 Hz displays. Right-to-left and Asian scripts.

**Technical architecture.** `melofy-content` (formats), `melofy-library` (own lyrics and offsets), `melofy-ui` (`lyrics`, `timeline`, `clock`, `atmosphere`).

**Implementation approach.** Rendering first, limited to three options: another renderer of Slint, fewer pictures between words, or a drawn layer of our own for the sung line. The best result is chosen once by a short comparison. Then formats and editing.

**Dependencies.** Phase 4 (final position and device delay), Phase 2 (lyric components).

**Deliverables.** Final lyrics view, supported formats, timing tool, a short report on the rendering choice.

**Acceptance criteria**
- Words follow the sound on wired and Bluetooth devices, after a correction if needed
- An even rhythm on a real 144 Hz display and a 180 Hz display
- Processor use at most 15 % of one core as the limit; 8 % remains the target, and a miss is documented with its reason
- Nothing is drawn while the view is covered, paused or closed
- Every supported format has test files, and damaged ones do no harm

**Testing.** *Automated:* parsers with hostile input, timing calculation, pictures in all scripts. *Manual:* **the physical 144 Hz display**, singing along to real songs, a five-minute processor check.

**Risks.** The present renderer redraws the whole window for each picture, so the target may need a deeper change. The limit keeps that from blocking the phase.

**Excluded.** Lyrics from internet services, until their legal position is clear; automatic recognition of words; lyrics from servers (8).

**Complete when** the owner approves the experience on both displays and the rendering decision is final.

---

## Phase 7: Windows integration

**Objective.** Melofy behaves like a good Windows program, also when its window is not visible.

**Why it is necessary.** Media keys, tray and "Open with" are missing, and a second start opens a second window on the same library. This phase completes the local player.

**Features and functionality**
- Windows media controls with cover, media keys, headset buttons
- Taskbar buttons and progress; jump list
- **One running Melofy:** a second start brings the window forward and hands over its files
- "Open with", file associations, dropping files and folders from Explorer
- Tray with playback while the window is closed; start with Windows (off by default)
- Notifications and global shortcuts (off by default)
- Real full screen; window position remembered for each display; Snap Layouts; moves between displays with different scaling
- Finished accessibility: Narrator, high contrast, text size of Windows

**Exact scope.** Windows 10 (22H2) and Windows 11, 64-bit. Everything intrusive is off until the user turns it on.

**Technical architecture.** `melofy-platform` gets one adapter for each ability, with a fake for tests. Adapters send commands and read snapshots like the window does; they hold no rules. `melofy-desktop` handles the single instance and start parameters.

**Implementation approach.** Media controls first, because they prove that the player works without a window. Then the single instance, which "Open with" needs. Then tray, window behaviour, and accessibility as the final pass.

**Dependencies.** Phases 4 and 5 (final player and queue), Phase 2 (settings, compact window).

**Deliverables.** All integrations with settings, an accessibility report, and a **portable test version of the complete local player**.

**Acceptance criteria**
- Media keys work with the window closed, minimised or covered
- Any number of starts leads to one program and one window
- Files opened from Explorer play at once, without joining the library unasked
- Real full screen has no border (backlog)
- With the window closed, playback uses at most 1.5 % of one core
- The main tasks can be done with Narrator and without a mouse

**Testing.** *Automated:* adapters with fakes, start parameters, accessibility names. *Manual:* Snap menu, two displays, 150 % scaling, sleep and lock screen, **Narrator**.

**Risks.** File associations without an installer are limited, so they are finished with Phase 10. Each Windows version behaves a little differently.

**Excluded.** Discord, scrobbling, Windows widgets, remote control, more than one main window (a deliberate decision, not a gap), ARM64.

**Complete when** the owner has used the local player for a normal working week without returning to another one.

---

## Phase 8: Music servers (OpenSubsonic)

**Objective.** Music from the user's own server (Navidrome and compatible) appears beside local music and feels the same.

**Why it is necessary.** Servers belong to version 1 by an [accepted decision](technology-decisions.md#7-music-sources). The provider exists and is tested only against our own fake server.

**Features and functionality**
- Add a server with a test of the connection; several servers; health display
- Browse, search, covers, favourites, playlists and play reports, as far as each server supports them
- One library view with a filter by source, and a source label
- Playback with a quality choice, buffering, seeking and gapless joins
- Lyrics from the server, with line or word times **if the server offers them**
- Offline copies of songs, albums and playlists with a limit, **if the server and the account permit downloads**
- Functions a server does not have are absent for that server, with a short explanation in its settings
- The local file is preferred when the same song exists in both places

**Exact scope.** The public OpenSubsonic specification for reading, playing and the listed changes. Sign-in by API key, otherwise by token. HTTPS, and plain HTTP only in private networks.

**Technical architecture.** `melofy-providers` and `melofy-net` exist and are completed. New: a resolver in `melofy-core` that picks a reference by health and preference, matching of recordings ([rules](providers.md#matching-recordings)), a server catalogue in `melofy-library`, and secrets in Windows Credential Manager through `melofy-platform`.

**Implementation approach.** Compare the provider with the full specification first. Then a real server over HTTPS, before any screen is connected. Catalogue and matching follow, offline copies last.

**Dependencies.** Phase 3 (recording and track reference), Phase 5 (playlists, favourites), Phase 6 (lyrics), Phase 2 (server screens).

**Deliverables.** Complete server support, a table of tested servers and versions, a guide for users.

**Acceptance criteria**
- Sign-in, browsing, playing and seeking work with **a real server over HTTPS**, and with at least two server programs
- Losing the network never blocks the window; local music goes on
- No password, key or token appears in files, logs or messages
- Lyrics and offline copies follow what the server reports about its extensions and the account's rights. A refusal during use is explained once, and nothing is promised beforehand
- When a permission is withdrawn, existing offline copies follow the rule of the server: Melofy asks again at the next connection and removes what is no longer allowed
- An invalid certificate is refused with a clear explanation
- Version words such as "live" are never merged with the studio version
- 50,000 server songs stay within the performance limits

**Testing.** *Automated:* contract suite, recorded answers, broken and hostile servers, matching. *Manual:* a real server at home and over the internet, network switched off during a song.

**Risks.** Servers differ from the specification. Wrong matches are very visible, so uncertain ones stay separate. **A test server is needed from the owner, or permission to set one up.**

**Excluded.** YouTube, Spotify and similar services; Jellyfin; internet radio; podcasts; server administration.

**Complete when** the owner can use a server and local files together without having to think about the difference.

---

## Phase 9: Quality, performance and security

**Objective.** Show that the complete player is stable, fast and safe on more than one computer. **No new functions.**

**Why it is necessary.** Some faults appear only after hours, on weak computers, or with unusual hardware. All long tests were moved here on purpose.

**Features and functionality.** Only corrections. Plus a problem report that stays on the computer unless the user sends it.

**Exact scope**

| Area | Contents |
|---|---|
| Endurance | The postponed 30-minute checks of playback, rest and idle; eight hours of playing; the slow rise in memory seen in Phase 1 |
| Performance | All [budgets](performance-targets.md), also on a computer with 2 to 4 cores and 8 GB |
| Compatibility | Windows 10 and 11; Intel, AMD and NVIDIA graphics; several audio devices; 100 to 200 % scaling |
| Security | Fuzzing of tags, covers, lyrics, playlists and server answers; review of `unsafe` code, network and secrets; known weaknesses in dependencies |
| Data | Full disk, crash and power loss during writing, every migration |

**Technical architecture.** All packages, the existing tools (`tools/measure.ps1`, `tools/gate.ps1`, `tools/lab`), and scheduled checks on GitHub if the owner agrees.

**Implementation approach.** Measure everything once, sort the findings by severity, correct, and measure again what was changed. Long runs take place overnight or on a second computer.

**Dependencies.** All functions finished (Phases 2 to 8).

**Deliverables.** Quality report, corrected faults, final performance table, security notes, a list of accepted limits.

**Acceptance criteria**
- No crash, hang or lost data in any test; no open serious fault
- Eight hours of playing without a drop-out, and memory growth of at most 15 MB
- Every budget is within its limit, or the owner has accepted the difference in writing
- No known serious weakness in a dependency

**Testing.** This phase *is* the comprehensive test. A small group of testers with their own collections joins in, using the portable version.

**Risks.** A second, slower computer and other graphics cards are not available yet. Late findings can reach deep; a release date is set only after this phase.

**Excluded.** New functions, redesign, installer.

**Complete when** the report is accepted and only documented, minor limits remain.

---

## Phase 10: Packaging and public release

**Objective.** Anyone can install, update and remove Melofy safely.

**Why it is necessary.** Unsigned programs are blocked or distrusted by Windows, and without updates faults stay with the users.

**Features and functionality**
- Installer for one user without administrator rights, portable version, clean removal
- Signed files, signed updates, stable and preview channel
- File associations completed by the installer
- Licence notices for all dependencies and the font inside the program
- Website text, help, privacy statement, release notes

**Exact scope.** Windows 64-bit. Direct download first; Microsoft Store if the owner wants it or if signing makes it necessary.

**Technical architecture.** Velopack as [planned](architecture-plan.md#packaging-and-release), a release build on GitHub, stored debug symbols, `melofy-desktop` with an update check once a day that can be turned off.

**Implementation approach.** Settle licence, name and certificate first, since they take the longest. Then installer and updates with a test channel, a closed beta, a public beta, and version 1.0.

**Dependencies.** Phase 9.

**Deliverables.** Signed installer, portable version, update channel, documentation, **version 1.0**.

**Acceptance criteria**
- A person without help installs Melofy on a fresh Windows and plays a song within two minutes
- An update keeps library, playlists and settings; a failed one returns to the old version
- Removal leaves the music untouched and asks about personal data
- The size of the download is stated and explained. **25 MB is a goal, not a limit:** no function, codec, accessibility feature or quality is removed only to reach it
- No personal or local path is contained in the program
- A repeated build from the repository gives the same program version

**Testing.** *Automated:* install, update from every beta, return and remove, on fresh virtual computers. *Manual:* closed, then public beta.

**Risks.** Price and availability of a certificate for a private person in India are unknown. The licence of Melofy, the name "Melofy" and the AAC question need decisions, partly with a lawyer.

**Excluded.** Other systems, ARM64, paid functions, accounts.

**Complete when** version 1.0 is public and the first update has reached users through the normal channel.

---

## After version 1.0

Not planned, only collected: internet radio and podcasts, Jellyfin, scrobbling, Discord, lyrics services, tag editing, more interface languages, pairing with Melofy Android, Linux, exclusive audio mode.

## Decisions needed from the owner

| Question | Needed for |
|---|---|
| Which server can be used for testing? | Phase 8 |
| Who has a slower computer for testing? | Phase 9 |
| Open source, free or paid? Which name and certificate? | Before Phase 10; better earlier |

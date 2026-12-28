# Known issues, limits and postponed tests

28 December 2026. The phase numbers are those of the roadmap before 28 December 2026, unless marked "new".

## Faults

| Fault | Phase |
|---|---|
| A shortened Ogg file ends early without a message ([playback.md](../reports/playback.md)) | 4 |
| Real full screen keeps an 8-pixel border. The window does not use it yet ([framework.md](../reports/framework.md)) | 7 |
| A second start opens a second window on the same library. Only one should run | 7 |
| The test `a_thousand_random_commands` failed once and then passed seven times: after many commands at once, no sound was heard. The cause is unknown | new 1 |

## Missing or limited

| Limit | Phase |
|---|---|
| **YouTube gives some visits only the first minute of every song:** 6 of 16 on 28 December 2026. Melofy stops and says so. It does not get around this, see [STREAMING.md](STREAMING.md#when-youtube-refuses) | stays |
| YouTube Music works through an undocumented interface that can change on any day, and its terms do not allow it | stays |
| Some songs need an account or are blocked. They are passed over with a message | new 4 |
| Online songs have no lyrics | new 5 |
| YouTube Music: podcasts, moods and "show all" of an artist are left out | new 3 |
| New files are found at the start or with "Look for new songs" | 3 |
| A renamed or moved file counts as a new song | 3 |
| Search compares beginnings of names; it does not forgive typing mistakes | 3 |
| "Undo" after forgetting a folder reads it again, so its songs count as newly added | 3 |
| A changed cover shows in the cover grid only after a restart or after much scrolling | 3 |
| A cover added later as a picture file does not change the colour of the spine | 3 |
| Loudness, equaliser, crossfade, choice of device | 4 |
| M4A files without padding data keep 5 to 51 ms of silence at the end; the file does not say more | 4 |
| No playlists; the queue is lost on closing | 5 |
| The full lyrics view uses about 13 % of one processor core, target 8 %. Slint's renderer redraws the whole window for each picture. **Does not block development** | 6 |
| A theme changed in Windows while Melofy runs is followed; high contrast is not | 7 |
| No media keys, tray, "Open with" or drag and drop | 7 |
| OpenSubsonic was tested only against our own fake server, without HTTPS, and is not connected to the window. Its calls must be compared with the full specification | 8 |
| The program file contains the name of the folder in which it was built. Release builds must replace it | 10 |

## Postponed tests

| Test | Phase |
|---|---|
| A real music collection (so far only generated files) | 3 |
| Listening with real music; unplugging a device; Bluetooth; AAC from shops and other encoders | 4 |
| Lyrics on a physical 144 Hz display (calculated only) | 6 |
| Narrator, Snap menu, moving between two displays, 150 % scaling by hand | 7 |
| A real server over HTTPS | 8 |
| 30-minute checks of playback, rest and idle; eight hours of playing; the slow rise in memory seen in Phase 1 | 9 |
| A slower computer, other graphics cards, Windows 10 | 9 |

None of these stops development before its phase.

## Notes for tests

- Two tests are ignored on purpose: one writes the demo songs, one prints how long covers take.
- The tests in `youtube.rs` need the internet and the real service, so they are ignored as well: [STREAMING.md](STREAMING.md#measured-on-28-december-2026).
- Format tests fail without `media/`. See [DEVELOPMENT.md](DEVELOPMENT.md#tests).

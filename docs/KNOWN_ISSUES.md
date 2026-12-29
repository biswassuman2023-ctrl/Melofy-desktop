# Known issues, limits and postponed tests

29 December 2026. The phase numbers are those of the roadmap before 28 December 2026, unless marked "new".

## Faults

| Fault | Phase |
|---|---|
| A shortened Ogg file ends early without a message ([playback.md](../reports/playback.md)) | 4 |
| Real full screen keeps an 8-pixel border. The window does not use it yet ([framework.md](../reports/framework.md)) | 7 |
| The test `a_thousand_random_commands` failed once and then passed seven times: after many commands at once, no sound was heard. The cause is unknown | new 1 |

## Missing or limited

| Limit | Phase |
|---|---|
| **YouTube gives some visits only the first minute of every song:** 6 of 16 on 28 December 2026. Melofy stops and says so. It does not get around this, see [STREAMING.md](STREAMING.md#when-youtube-refuses) | stays |
| YouTube Music works through an undocumented interface that can change on any day, and its terms do not allow it | stays |
| Some songs need an account or are blocked. They are passed over with a message | new 4 |
| Lyrics have no translation: no open service offers one | new 5 |
| Lyrics are looked up again after a restart; they are kept in memory only, for the last 16 songs | new 5 |
| YouTube Music: podcasts, moods and "show all" of an artist are left out | new 3 |
| New files are found at the start or with "Look for new songs" | 3 |
| A renamed or moved file counts as a new song | 3 |
| Search compares beginnings of names; it does not forgive typing mistakes | 3 |
| "Undo" after forgetting a folder reads it again, so its songs count as newly added | 3 |
| A changed cover shows in the cover grid only after a restart or after much scrolling | 3 |
| Loudness of a file on this computer is measured at ten places when it is loaded, not over the whole song | stays |
| At most 30 seconds of silence at the end are skipped; a longer pause counts as part of the song | stays |
| The media controls of Windows name a copy that was not installed by its file | 10 |
| The installer has no certificate that Windows knows, so Windows may warn when it was loaded with a browser | 7 |
| M4A files without padding data keep 5 to 51 ms of silence at the end; the file does not say more | 4 |
| Playlists can be brought from Spotify and deleted, but not made or changed in Melofy | open |
| Guests cannot hear songs from the host's own files; each Melofy plays the song itself | stays |
| A room in the home network is not encrypted, and ends when the host leaves | stays |
| The full lyrics view uses about 8 % of one processor core at 1440×900, the target. Not yet measured on a slow computer | 6 |
| A theme changed in Windows while Melofy runs is followed; high contrast is not | 7 |
| No "Open with" or drag and drop from the Explorer | 7 |
| OpenSubsonic was tested only against our own fake server, without HTTPS, and is not connected to the window. Its calls must be compared with the full specification | 8 |
| The program file contains the name of the folder in which it was built. Release builds must replace it | 10 |

## Postponed tests

| Test | Phase |
|---|---|
| A real music collection (so far only generated files) | 3 |
| Listening with real music; unplugging a device; Bluetooth; AAC from shops and other encoders | 4 |
| Lyrics on a physical 144 Hz display (calculated only) | 6 |
| Narrator, Snap menu, moving between two displays, 150 % scaling by hand | 7 |
| Real accounts at Google, Discord and Last.fm; a real file from Spotify; two real computers in one room; `melofy-relay` on the internet | after the owner's sign-ins |
| A real server over HTTPS | 8 |
| 30-minute checks of playback, rest and idle; eight hours of playing; the slow rise in memory seen in Phase 1 | 9 |
| A slower computer, other graphics cards, Windows 10 | 9 |

None of these stops development before its phase.

## Notes for tests

- Two tests are ignored on purpose: one writes the demo songs, one prints how long covers take.
- The tests in `youtube.rs` need the internet and the real service, so they are ignored as well: [STREAMING.md](STREAMING.md#measured-on-28-december-2026).
- Format tests fail without `media/`. See [DEVELOPMENT.md](DEVELOPMENT.md#tests).

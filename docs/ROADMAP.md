# Melofy Desktop roadmap

**28 December 2026. Replaces the roadmap of the same day**, which stays in the history of this file. Older documents still use its phase numbers.

Melofy is a player for **online music and for the music on this computer**.

| Phase | What the owner gets |
|---|---|
| **1. Streaming** | Search YouTube Music and play: songs, albums, artists, playlists, home page, song radio, queue |
| **2. Settings** | Playback, sound and equaliser, crossfade, lyrics, appearance, storage, network |
| **3. New interface** | A completely new design. The owner chooses from two or three pictures before anything is built |
| **4. Account and library** | Sign-in, liked songs, the user's playlists, history |
| **5. Lyrics** | Synced lyrics from the internet, word by word, full screen |
| **6. Extras** | Chosen by the owner: themes, mini player, Discord, Last.fm, listen together, Spotify transfer |
| **7. Windows and release** | Media keys, tray, installer, updates, final tests |

**Kept from before:** audio engine, local library, provider contract, basic lyrics, search, storage of settings. **Rejected by the owner:** the look built as "Phase 2: UI and design system". It stays only as a stand-in until Phase 3.

## Rules

- A phase ends with something the owner can open and judge. The next one begins after that.
- `melofy.exe` shows only what works.
- No code from other players: [LICENSING.md](../LICENSING.md).
- Melofy does not get around bot checks, Premium limits or copy protection.

## Phase 1: what the first test showed

Three searches and three songs, without an account, on 28 December 2026:

| Request | Result |
|---|---|
| Search in YouTube Music | Works, 0.4 to 0.6 seconds |
| Address of the audio, asked directly (InnerTube, `VISIONOS` client) | Refused three times: "Sign in to confirm you're not a bot" |
| The same, repeated later | Refused again |

**Built:** the catalogue, `crates/melofy-providers/src/youtube`: search with filters, home page, artists, albums, whole playlists, song radio, covers. Checked with the real service. **Missing:** playing, and the connection to the window.

**Open decision of the owner:** how songs from YouTube are played.

**Done when** any normal song can be searched and played, and a whole playlist runs through without stopping.

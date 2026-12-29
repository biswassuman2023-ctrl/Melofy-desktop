# Streaming

28 December 2026. How Melofy finds and plays online music, what it may do, and where it stops. Streaming is a core part of the product.

## Parts

Each part knows only its neighbour. Another service needs a new provider, not a new player.

| Task | Where | How |
|---|---|---|
| Search, home page, albums, artists, playlists, song radio | `melofy-providers/src/youtube/mod.rs`, `read.rs` | InnerTube, the interface behind YouTube Music's own web page |
| Which song is meant | `melofy-provider-api` `ItemId`, `melofy-online/src/known.rs` | The provider's text name gets a number. Online numbers have their highest bit set, so they never meet local ones |
| Titles, covers, colours | `melofy-online`, `melofy-library` `picture` | From the rows of the lists; covers are opened with the same limits as local ones |
| Loading lists | `melofy-online/src/load.rs` | Four threads, 100 songs at a time; the first page can be played while the rest arrives |
| Where the audio lies | `melofy-providers/src/youtube/play.rs` | One request for each song, shortly before it is needed |
| Fetching it | `melofy-net` `HttpSource` | Pieces of 256 KB, up to four ahead, one connection for each song |
| Decoding | `melofy-engine/src/decode.rs` | Opus in WebM, AAC in MP4 |
| Playing, joining, seeking | `melofy-engine` | The same engine as for local files. It does not know where bytes come from |
| Queue, next song, errors | `melofy-core` `Session`, `Queue` | Prepares the next song during the current one; a list may still grow |
| Window | `melofy-ui` | Place "YouTube Music" (Ctrl+5), and results in the search (Ctrl+K) |
| Sign-in | `melofy-providers/src/youtube/account.rs` | Google's official interface, only for reading lists: [CONNECTIONS.md](CONNECTIONS.md). Playing never uses it |

## One song, from the click to the sound

1. The session puts the list into the queue and opens the first song on its own thread.
2. The provider sends the video's name and the visitor ID to YouTube, in the form of YouTube's app for the Vision Pro. That answer contains plain addresses of whole files. The visitor ID is the anonymous number that YouTube gave with its first answer. Melofy keeps it until it is closed and does not store it.
3. It takes Opus with about 130 kbit/s, otherwise AAC with 128, otherwise 48.
4. Bytes go to the decoder as they arrive.
5. Addresses run out after six hours. An old or refused one is renewed **once**; a second refusal is final.

## Possible and authorised are different things

| Capability | Technically | Authorised | Melofy |
|---|---|---|---|
| Local files, own OpenSubsonic server | Yes | Yes | Yes |
| Search and lists of YouTube Music without an account | Yes, undocumented | **No.** YouTube's terms do not allow it | Yes, the owner's decision |
| Audio through the request of YouTube's Vision Pro app | Yes, undocumented | **No,** as above | Yes, the owner's decision |
| Songs for Premium members, or with an age check | Only with an account | Only for that account | No. Says so and goes on |
| Going on after "confirm you're not a bot" | Other players do it | **No** | **No** |
| Going on after the file server demands proof of a genuine app | Other players do it with another kind of stream | **No** | **No** |
| Scrambled addresses, DRM | – | **No** | **No** |

A refused check is an answer, not a fault to work around. Melofy does not change its visitor ID, its client, its kind of stream or its network route after one, and makes no proof tokens.

## When YouTube refuses

| What happens | What Melofy does |
|---|---|
| One song is missing, blocked or needs an account | Says so and plays the next one |
| "Confirm you're not a bot" | Stops, keeps the queue, asks YouTube for no song during ten minutes |
| **Only the first megabyte of every song arrives,** about a minute | The same, with its own message |
| No connection | Waits, then stops and keeps the queue |

The third case is the most important limit. YouTube seems to decide it for each visitor ID, which means for each start of Melofy: of 16 visits on 28 December 2026 that went past the first megabyte, **6 were cut off** and 10 were not, on the same computer and network. Visits at the same moment differed. This is an observation, not something YouTube documents. Waiting may not help within the same visit.

## Measured on 28 December 2026

One computer, one connection in India, sound into memory.

| Check | Result |
|---|---|
| Two playlists (international, Hindi), whole songs one after the other | 20 songs, no error |
| Songs in seven languages, whole | 8 of 8 |
| Jumps to the middle and the end of 16 songs, with skips | No error, slowest 0.15 s |
| From "play this list" to the first sound | 0.4 to 0.7 s |
| Whole file of one song, in one stream | 2 to 18 s |

One stream is therefore enough: a song of four minutes arrives at least ten times faster than it plays. Several parts at once would only add requests.

Repeat the checks. They need the internet and print `REFUSED` if YouTube cuts the visit off:

```powershell
.\dev.cmd test -p melofy-online --test youtube -- --ignored --nocapture
```

With the window, by keyboard and without sound:

```powershell
.\target\debug\melofy.exe --data C:\Temp\melofy-test --volume 0 --walk-online C:\Temp
```

## Risks

- YouTube can change or close this interface on any day. Then online music stops until Melofy is changed; local music does not.
- It is against YouTube's terms. That matters for a public release and must be decided before Phase 7.

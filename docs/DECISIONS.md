# Decisions

What was decided during the work, and why. The 18 basic decisions about language, framework, storage and others, with the rejected alternatives, are in [technology-decisions.md](technology-decisions.md). What we build ourselves and what we take: [build-versus-adopt.md](build-versus-adopt.md).

## Approved by the owner

27 December 2026: version 1 plays local files and OpenSubsonic servers; the creative direction. 28 December 2026:

1. **Slint stays** as the framework.
2. **One thread per deck** in the audio engine.
3. **The Boost licence (BSL-1.0) is allowed** for `clipboard-win` and `error-code`, which Slint needs on Windows.
4. **Phase 1 is closed.** Development of the product begins, and postponed tests move to the phase where they are useful.
5. **New roadmap** with whole phases instead of milestones, and a permanent project with its own repository. Approved with four refinements: existing brand, a stated loudness method, server functions by capability, and 25 MB as a goal.
6. **The existing Melofy brand is used.** Star mark on rose, and the "melofy" wordmark. No new identity.
7. **GitHub Actions** check formatting, lint, tests and a release build on every push and pull request.
8. **The repository stays public for now.** Commits use the owner's GitHub noreply address.
9. **Streaming is a core part of Melofy,** with YouTube Music as the first source, although its terms do not allow unofficial access. Local music stays.
10. **No project licence is chosen** without the owner's approval.

## Decisions

### Sound
- **One thread per deck, not one for both.** The brief proposed one decoding thread. A file that hangs, such as a sleeping disk or a server, would then also stop skip and seek. Now each deck reads on its own thread, and a control thread that never waits joins, converts and fills the ring buffer. The callback still only copies.
- **The ring holds three times the sound we need.** The engine can take back the last 250 ms before they are played, so the next song can change in the final moments of the current one.
- **Fades of 5 ms** after seeks and refills hide clicks. A song that starts at its first sample is not faded, otherwise gapless would not be exact.
- **Rate conversion** with `rubato`, and only if a song's rate differs from the device's.
- **Padding is our own work.** Symphonia trims MP3 but not AAC or ALAC in M4A, and leaves the start delay of Ogg Opus in. The engine reads the edit list, the iTunes gapless tag and the Opus header itself.
- **The volume slider follows loudness:** gain = position to the power 1.661, so half the way sounds half as loud (10 dB).

- **Equaliser, balance and speed work behind the ring buffer.** Before it, each change would be heard a quarter of a second late, or everything would have to be decoded again.
- **Same loudness is on from the start,** with limits of -15 and +6 dB and a soft limiter, because online songs differ by more than 10 dB.
- **Songs of one album are never mixed or parted,** whatever is set: their order and their gaps belong to the album.

### Queue
- **Similar songs follow only when the queue has ended,** and only ones that were not in it.
- Switching shuffle off keeps the songs already played and goes on in the original order after the current song.
- Songs that cannot be opened are skipped and leave the round, so a list of broken songs with repeat ends instead of turning for ever.
- Silent entries of the generated library say that they have no sound.

### Window
- **Font: Segoe UI Variable,** which is part of Windows 11. It suits the glass, and nothing has to be loaded or shipped. Archivo is gone.
- **The display sets the rhythm of the lyrics.** A thread waits for its refresh and lets every third one (180 Hz) or second one (144 Hz) start a picture. A timer cannot do this: its pictures end at any point of a refresh. Words and progress share each picture.
- **Whether the window is covered is asked once per second,** not for every picture. The question walks through all open windows.
- **Own title area** with real Windows behaviour. The frame answers Windows' hit tests; Slint draws the buttons.
- **No drawing hook in normal use.** Slint's FemtoVG renderer may rebuild its pipelines with a hook ([issue 12030](https://github.com/slint-ui/slint/issues/12030)). Only the measuring switch `--frames` uses one.
- **Rows are models of visible lines only.** 50,000 songs never become 50,000 elements.
- **Slint cuts text at its own box.** Every text that can show a name gets a higher box, otherwise Hindi and Bengali lose their upper signs.

### Windows
- **Closing ends Melofy** unless the user wants it to go on beside the clock. A program that stays without being asked is a surprise.
- **The search asks YouTube Music for published songs first** and for everything else when these are there. So official recordings stand on top. Together with the songs it asks for suggestions, a small answer that also names the artist and the songs that are meant: for "arij" the songs alone would not contain Arijit Singh.
- **Enter takes the best result, not the first suggestion.** Suggestions disappear once a search was chosen.

### Library
- **Reading only.** Music folders are never written to. Forgetting a folder removes its songs from the database, not from the disk.
- **One database file**, `melofy.db`, in `%LOCALAPPDATA%\Melofy`. One thread writes. The window reads from lists in memory, so a scan never holds it up.
- **Identifiers stay** when a file changes or disappears for a while. Missing files are remembered for 90 days. If a whole folder cannot be read, for example an unplugged disk, nothing is called missing.
- **Which songs form an album:** title and album artist. Without an album artist, title and folder, with "CD 1" and "Disc 2" joined. Without an album tag, the folder name.
- **Not read:** links, files that exist only in the cloud (reading would download them), files starting with `._`.
- **Pictures are untrusted.** Size, side and memory are limited, and a failing decoder does not end the program.
- `rusqlite` (MIT) with SQLite (public domain) built in, as the evaluation proposed. `image` (MIT or Apache-2.0) opens JPEG, PNG and WebP covers. Both were chosen for age and tests; writing either ourselves would be worse.
- `melofy-content` is new: colours, lyrics files, tags and search text, used by the library, the demo and the providers alike.
- **Search and lists live in memory,** not in SQLite. That is fast at 50,000 songs and needs no second index.

### Providers
- **YouTube Music through InnerTube:** the web page's requests for lists, the Vision Pro app's request for audio. Its answers hold plain addresses, so nothing has to be unscrambled.
- **A refused check is final.** No other identity, kind of stream or network route is tried, and no proof token is made. A refused address is renewed once, because it may have run out.
- **After a bot check or a cut-off song, playback stops** instead of running through the list, and YouTube is asked for no song during ten minutes.
- **One stream for each song,** not several parts at once: it is already more than ten times faster than playing.
- **The visitor ID is not stored.** Nothing on the disk connects one use of Melofy with the next.
- `ureq` instead of `reqwest`: no async runtime for a handful of requests. The [evaluation](framework-and-libraries.md) proposed `reqwest`; this is open for production.
- An API key travels in the address, as OpenSubsonic wants it. No program here writes a log. When one is added, the lines of `ureq` must be left out, because they may contain the address.
- Plain HTTP only to this computer and private networks. Tailscale addresses (100.64.0.0/10) are refused for now.

### Project
- **`rustfmt` decides the formatting,** with lines of up to 120 characters, and `clippy` must report nothing. Four of its rules are off, with reasons in `Cargo.toml`.
- **The tool chain lies in `.toolchain`** inside the project folder, ignored by Git. The computer has no other Rust, and the project must not depend on a temporary folder.
- **Generated test audio is not in Git.** It is 105 MB and can be made again with one command.
- **The database file is refused, not changed, if it comes from a newer Melofy.**

## Licences
- [reports/dependencies.md](../reports/dependencies.md) lists everything; `node tools/licences.js` makes it again.
- **`symphonia-format-mkv`** (MPL-2.0) reads WebM, the container of YouTube's Opus files.
- **LAME is LGPL-3.0** (`mp3lame-encoder` 0.3.0, `mp3lame-sys` 0.2.1). It is only in `tools/lab`, which makes test files. No player contains it.
- **`clipboard-win` and `error-code` are BSL-1.0** (Boost), now allowed. Four packages offer the Unlicense or MIT; we use MIT. All come with Slint's window library.
- **Slint** is used under its royalty-free licence. It requires the "About Slint" element: Settings, About.
- **`winresource`** 0.1 (MIT) puts the icon and the name into the program file while building. Nothing of it is in the program.
- No package is patched or taken from outside crates.io.

## Sources
- Public documentation and the source of the packages we depend on. Slint's documentation for `AboutSlint` and the element names. No outside code was copied.
- The gapless tag, edit lists, the Opus header and the OpenSubsonic calls were written from general knowledge of the public formats. **The OpenSubsonic specification was not opened**, so names must be checked against it before a real server is used.
- **For the streaming phase, the source of Aeri (GPL-3.0) was read** at the owner's request, to learn how YouTube Music answers. Its code was not copied, and Melofy's parts were written anew, but by the same assistant that had read it. This is weaker than the separation that [LICENSING.md](../LICENSING.md) describes; keep it in mind when a licence is chosen.
- Before that, no source of another player was read. Two helpers briefly went past our stricter rule for the shared package folder: one listed names matching `symphonia*`, one searched inside two Symphonia packages. Both are declared dependencies.

## Interface (Phase 3)
- **Light glass, menu at the left or floating:** the owner's choice between three styles and their mixtures.
- **Slint cannot blur what lies behind an element.** So the cover is blurred once for each song into a small picture, and the panels are half transparent. This also costs least: nothing is calculated while the window is drawn. Menus are solid, because text would shine through.
- **Slint's software renderer is the standard.** With the graphics card, 80 % of the memory of Melofy belonged to its driver. Without it, only what has changed is drawn again. On screens above 2560×1600 the card is used, because a full window would take too long there. `--renderer` chooses by hand.
- **The background follows the glass, not the other way round.** It is lightened or darkened until quiet text has a contrast of 4.5, with every cover.
- **Fixed limits for pictures in memory:** 16 MB for tiles, 3 MB for small covers. The old look kept the large cover all the time; now only the full and the mini player load it.
- **No moving background behind the lyrics** any more. It drew the window 15 times per second.
- **The brand is the existing one,** unchanged. The star was traced from the picture, so that it is sharp at every size.
- **Settings are stored as version and text, one entry for each value.** A damaged entry costs only itself.
- **Pictures are compared on the development computer,** not on GitHub, whose machines have no graphics card.
- **Actions instead of questions:** what can be undone happens at once, and a message offers to take it back.

## Lyrics from the internet (Phase 5)
- **Only LRCLIB, although Aeri uses many services.** It is open to every program, needs no key, and had lyrics for all songs we tried. Not used: the server of Aeri, which is private; Better Lyrics, which asks for a check against robots; NetEase, which is not open to other programs; Unison, whose licence excludes programs that are sold and are not open source, and which had nothing that LRCLIB lacked in eleven songs.
- **Another length is another recording.** Times are taken only from an entry whose length differs by 3 seconds at most. Otherwise the text is shown without times: right words at a wrong moment are worse than none.
- **An own small reader for Lyricsfile,** the form of LRCLIB with word times. It understands the plain YAML that programs write and gives up on anything else; then the times of the lines are used. A complete YAML library would be larger than everything else about lyrics.
- **Aeri's lyrics code was read** for its services and its order of asking. No code was copied; the remark about Aeri under "Sources" applies here as well.

## Account and extras (Phases 4 and 6)
- **Google's official sign-in and its public interface,** read only. Aeri takes over the cookies of a signed-in browser; Melofy does not. The price: a key of one's own, and no history from YouTube.
- **Spotify through files.** Aeri signs in with a cookie of Spotify's web player. Melofy reads the copy of the account data that Spotify gives to everyone.
- **Listening together has a meeting place of our own,** `melofy-relay`, which is also part of the player for the home network. It passes on names, songs and positions, never audio. The server of Aeri is private and is not used.
- **One quiet thread for Discord and Last.fm,** and only while one of them is on. A room has its own only while it is open.
- **A fixed theme draws its background once,** not for each song, so it costs less than the colours of the cover.
- **The strong colour of a theme is made darker or lighter until signs on it can be read,** also for a colour the user types.
- **Of Aeri, the README, the privacy page and the introductions of four files were read** for this. No code was copied; the remark about Aeri under "Sources" applies here as well.

## Installer and updates (Phase 7)
- **An installer of our own,** small and in Rust. It needs no outside tool, and the same program removes Melofy.
- **For one user, without an administrator.** So an update needs no question from Windows either.
- **Updates carry a signature (ECDSA P-256), checked by Windows' own functions.** Whoever could change the release page still could not give out a wrong Melofy. The size and SHA-256 of the installer are part of the signed text.
- **Nothing installs itself unasked.** Melofy looks once a day, says that there is a new version, and waits for the button. A switch turns the looking off.
- **No service in the background.** The timer sleeps in Melofy itself, and a thread exists only while it looks or loads.
- **The program tells Windows its own name only when it is installed,** because Windows takes the name and icon from the shortcut in the Start menu.

## Known faults of others
- `flacenc` 0.5.1 writes a wrong smallest block size into the FLAC header. The lab corrects it in our test files.
- Windows' AAC and ALAC encoder states no padding. Songs encoded with it keep 5 to 51 ms of silence at the end, in every player that has only the file to go by.

## Open questions
1. How do other players handle files without padding data? This can only be answered by looking at them, so it was not looked up.
2. Should shuffle-off continue after the current song, or after the last song played in order?

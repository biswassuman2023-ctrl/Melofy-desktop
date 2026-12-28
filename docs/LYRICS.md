# Lyrics

## Where they come from, in this order
1. **The user's own files:** an `.lrc` file beside the song, or lyrics in its tags.
2. **[LRCLIB](https://lrclib.net):** word times if there are any, then line times, then plain text.
3. **YouTube Music,** for online songs: the text that its page shows, without times.

The line below the lyrics names the source. Nothing is asked if "Look for lyrics on the internet" is off.

## Finding the same song
- "(feat. …)", "[Official Video]", "- 2012 Remaster" and the like are left out of the title. "Live", "Remix", "Acoustic" and other words for another recording stay.
- The title must be the same, and at least one artist.
- The length may differ by 3 seconds. Otherwise only the text is used, without times.
- Some rows of YouTube Music name no length. Then it is asked for once.

Code: `melofy-online/src/lyrics.rs` (asking and matching), `melofy-content/src/lyricsfile.rs` (word times), `melofy-content/src/lyrics.rs` (LRC).

## Limits
- At most three questions for each song, one song at a time. If the service says that it is busy, Melofy waits as long as it asks, or five minutes.
- The last 16 songs stay in memory. Nothing is written to the disk.
- Nothing is asked for a song that neither plays nor has its lyrics in view, such as the one of last time at the start.
- A failure is not taken for "no lyrics": the window says so, and opening the lyrics again asks again.

## What goes out
LRCLIB receives the title and the artist of each song that starts, and the name and version of Melofy. It says that it stores searches without the address of the visitor and may show popular ones. The settings page says where title and artist go.

## Rights
LRCLIB does not own the lyrics it collects and leaves their use to those who use it. For private use this is common practice. **Before Melofy is offered to others, this needs a legal look,** as the [plan](architecture-plan.md) already says.

## Check with real songs
```
./dev.cmd test -p melofy-online --test youtube -- --ignored --nocapture lyrics
```
It prints titles and times, but none of the words.

# Playback prototype: test report

28 December 2026, on the computer named in the [brief](../docs/phase-1-brief.md#test-computer).

**Recommendation: change the proposed architecture in one point.** Keep the ring buffer, the two decks and a callback that only copies. Give each deck its own thread, and let a separate control thread join, convert and fill the buffer. With one shared decoding thread, a file that hangs would also stop skip and seek.

The engine is its own package, `melofy-engine`. Its dependency tree holds 57 outside packages and no interface or network package ([list](dependencies.md)).

## Results

| Area | Result |
|---|---|
| Gapless, WAV and FLAC | **Pass.** Identical to the uncut signal, sample by sample |
| Gapless, ALAC | **Pass with padding data**, identical. Without it 12 to 51 ms of silence stay at the end |
| Gapless, MP3, Vorbis, Opus | **Pass.** Right number of samples, no click |
| Gapless, AAC | **Pass with padding data.** Without it 5 to 8 ms of silence stay at the end |
| Seeking | **Pass.** Position error 0 in every format that was tried; no old sound afterwards |
| Queue changes | **Pass**, also 75 ms before the end of a song |
| 12,000 random commands | **Pass.** 12 series of 1,000, no hang |
| Broken and slow sources | **Pass.** 18 damaged files; the reason is reported and the next song plays |
| Output device lost | **Pass, simulated.** Playback goes on where it was heard. No device was really unplugged |
| Callback rule | **Pass.** No allocation in the callback, neither in the test nor on the real device |
| Endurance | **Pass, shortened:** 7 and 6 minutes, about 4,200 song starts and seeks. [Details](#endurance) |

Tests: 75 for the engine and 16 for queue and session. All pass; the engine's were also run as a release build.

## Times

| | Measured | Target | Limit |
|---|---|---|---|
| Start a song until sound | 68 ms (44 to 74), 22 times | 80 ms | 150 ms |
| Seek until sound | 45 ms (35 to 47), 21 times | 50 ms | 120 ms |
| Next song, prepared | 0 samples of gap | 0 | 0 |
| Skip away from a file that hangs | 1 ms, computed in memory | – | – |

The first two were measured on the real device at volume 0, with WAV files. Most of the time is the device's own buffer. In the same 30 seconds there were 2,956 callbacks of 5 µs on average, 58 µs at most, and the buffer never ran empty.

## Formats

"Signal" is an original generated piece of 6 seconds. It was encoded whole, and again cut into two files. **Every file was made by us; no file from a shop or a real collection was tested.**

| Format | Rate, bits, channels | Encoder | Padding in the file | Whole and cut |
|---|---|---|---|---|
| WAV | 44.1/16 stereo and mono, 48/24, 96/24 | own tool | not needed | identical |
| FLAC | 44.1/16, 48/24, 96/24, 48/16 mono | flacenc 0.5.1 | not needed | identical |
| ALAC in M4A | 44.1/16, 48/24, 96/24 | Windows | **added by our tool** (edit list) | identical |
| ALAC in M4A | the same | Windows | none | music identical, then 28.6, 50.8 and 12.1 ms of silence |
| AAC in M4A | 44.1/16 | Windows, 192 kbit/s | **added by our tool** (edit list, iTunes tag) | right length, no click |
| AAC in M4A | 44.1, 48 | Windows, 192 kbit/s | none | then 5.4 and 8.1 ms of silence |
| MP3 | 44.1 CBR, 48 VBR, 44.1 mono | LAME 4.1 | LAME tag | right length, no click |
| Ogg Vorbis | 44.1 stereo, 48 mono | libvorbis (aoTuV) | page positions | right length, no click |
| Ogg Opus | 48 stereo and mono | libopus 1.6.1 | header and page positions | right length, no click |

- A change of rate between two songs is tested once: 44.1 kHz to 96 kHz on a 48 kHz device. The length is right to one sample and there is no gap.
- **The start of AAC from Windows' encoder is wrong** by up to 1,170 samples (25 ms). This is in the files themselves.
- For the lossy formats, the largest step between two samples at the join is never larger than the largest step elsewhere in the uncut song. That is what "no click" means here.

**Not tested:** AAC from Apple, YouTube, shops or fdk; HE-AAC; raw AAC; more than two channels; rates above 96 kHz; remote songs through the engine; files of several hours.

## Damaged files

| File | What happens |
|---|---|
| Empty | Refused: empty |
| Text, random bytes, absurd header, M4A without its header | Refused: not audio |
| Cut-off WAV, FLAC, MP3 | Plays what is there, then says it was cut off |
| Cut-off Ogg Vorbis and Opus | Plays what is there. **No message**, because such a file states no length |
| Noise in the middle of FLAC or MP3 | Goes on, says it is damaged. FLAC keeps its length, MP3 loses 0.12 of 6 seconds |
| MP3 named `.wav`, FLAC named `.mp3` | Plays. The name does not count |

One absurd WAV header makes the decoder library Symphonia stop with an internal error in a test build. The engine catches that, so only the song is refused.

## Endurance

Real device at volume 0, 34 files of all formats. No crash and no hang.

| | Run 1 | Run 2 |
|---|---|---|
| Length | 7 minutes | 6 minutes |
| Song starts and seeks | about 600 | 3,589 |
| Buffer ran empty | 1 time, while other programs were being built | 0 times |
| Longest callback | 2.4 ms | 0.19 ms |
| Private memory after 10 s, at the end | 6 MB, 7 to 10 MB | 6 MB, 10 to 13 MB |

**The memory of the process rose slowly in both runs.** A third run of 72 seconds with about 1,200 actions counted what the program itself holds: about 1 MB, level from the 20th second on. So we found no leak in our code. The rest is kept by Windows and its memory manager. **Eight hours, as the performance targets ask, were not run.**

## Faults found by the tests, now fixed

- A next song that was named after the end left the engine waiting for ever.
- A very short last song (20 samples) could start and end without being reported.
- A song that followed a pause of the buffer was faded in although it began at its first sample.
- ALAC files with padding data were not trimmed.

## Limits

- Everything was tried on one computer with one output device.
- Exclusive mode, equaliser, crossfade and volume levelling are not part of this prototype.
- Sound was compared by numbers only. Nobody listened: all runs were silent.

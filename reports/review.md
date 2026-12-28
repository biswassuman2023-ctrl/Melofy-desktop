# Independent review of the prototypes

28 December 2026. Done by the session that ordered the work, after it was finished.

| Check | Result |
|---|---|
| Tests | **Confirmed.** All 189 run again, all pass |
| Reported numbers | **Match the raw data**, except for the two points below |
| Independence | **No breach found.** In 636 logged tool calls the forbidden folder was never opened. A text comparison with the studied player found only ordinary Rust lines in common, such as imports |
| Licences | The licence list shows no GPL-only package in a player. LAME (LGPL) is used only in the tool that makes test files |
| Audio callback | Tests watch for memory use and waiting, and pass |
| OpenSubsonic | Sign-in, song fields, streaming and the time unit of lyrics agree with the public specification. **The pages of the other calls were not read** |
| Screens | Nine of the pictures viewed. They follow the approved direction |

## Corrections

### Condition 8, smooth lyrics: open, not passed

The condition says 99 % of frames within 16.7 ms. The report allowed 17.7 ms and counted only singing.

| Reading | Report, five runs | Review, two runs |
|---|---|---|
| Time to draw one picture, 99 % within | 4 to 6 ms | 5 and 8 ms |
| Distance between pictures up to 17.7 ms, singing only | 99.6 % | 95.7 and 94.9 % |
| Distance up to 16.7 ms, without the rests | not reported | 64 and 63 % |

Drawing is fast enough. The pictures are not released evenly. Other programs may have been using the computer during the review, so its values may be pessimistic. The rhythm should be tied to the display, and then measured again on a quiet computer.

### Condition 3, no frames at rest: confirmed

The raw values of the repeated series were missing and are now in [gate-repeated.csv](measurements/gate-repeated.csv): zero in all five runs. In the review, one run drew nothing. The other drew 51 frames in the first second, and then nothing.

## Other values of the review

| | Report | Review, two runs |
|---|---|---|
| Start until the first picture | 425 ms | 455 and 489 ms |
| Private memory while playing | 85 MB | 77 and 84 MB |
| Processor while playing | 1.24 % | 1.75 and 1.78 % |

All are inside the limits. Raw values: [review-check.csv](measurements/review-check.csv).

## To do before production

1. Even rhythm for the lyrics, and less processor use there (13.6 %, target 8 %).
2. Listening by a person, Narrator, a second monitor, unplugging a device.
3. The rest of the OpenSubsonic specification, then a real server.
4. A font that Melofy may ship. The present titles depend on a change to the Windows font in memory.
5. An eight-hour run, to settle the slow rise in memory.

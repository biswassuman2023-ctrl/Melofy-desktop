# Framework report: Slint 1.19.1

28 December 2026. Release build, 1280×800 at 100 %, 50,000 songs and 4,000 albums, on the computer named in the [brief](../docs/phase-1-brief.md#test-computer). FemtoVG renderer.

**Slint stays,** approved by the owner. All nine measured conditions pass by their median. Condition 8 (smooth lyrics) passes in a second round, by a [rule written before measuring](#8-rule-for-the-second-round); the original wording, 16.7 ms, still fails. Of the three conditions checked by eye or by data, one passes and two pass in part, because a person has to finish them.

## The gate

| # | Condition | Limit | Median | Range | Runs | Result |
|---|---|---|---|---|---|---|
| 1 | Start until the first picture is drawn, warm | 600 ms | **425 ms** | 393 to 458 | 5 | Pass |
| 2 | Private memory, idle, 50,000 rows, 1,000-pixel cover | 110 MB | **91.2 MB** | 90.1 to 97.1 | 5 | Pass |
| 3 | Frames in 30 s while nothing moves | 0 | **0** | 0 to 0 | 5 | Pass, see note |
| 4 | Processor while idle, over 60 s | 0.2 % | **0.08 %** | 0.00 to 1.90 | 5 | Pass by median, see note |
| 5 | Processor while playing, progress four times per second | 2 % | **1.24 %** | 0.40 to 1.70 | 5 | Pass |
| 6 | Processor, moving background at 30 per second | 8 % | **6.1 %** | 3.7 to 8.1 | 5 | Pass by median, one run over |
| 7 | Scrolling through 50,000 rows, 99 % of frames | 16.7 ms | **7.1 ms** | 6.9 to 8.4 | 5 | Pass |
| 8 | Word lyrics, pictures exactly 3 refreshes apart | 99 % | **100 %** | 99.86 to 100 | 5 | **Pass** by the [new rule](#8-result-of-the-second-round); the strict 16.7 ms fails with 54 % |
| 9 | Memory after 100 rounds through every screen | +5 MB | **+0.3 MB** | −0.6 to +1.4 | 5 | Pass |
| 10 | Text samples in eight scripts | all correct | correct | – | by eye | Pass, not seen by native readers |
| 11 | Narrator: transport, list position, selected row | works | data complete | – | 1 | **Part pass:** Narrator itself was not run |
| 12 | Snap Layouts, resizing, 100 % and 150 % | works | see below | – | 1 | **Part pass:** no real move between monitors |

Processor values are shares of one core. They include our audio engine in 5, 6 and 8.

### Notes

- **3:** A first series drew 5, 2, 0, 0 and 7 frames. The computer was in use, and rows light up under the mouse. The series in the table was repeated while recording the mouse: it was over the window for 0.8 s in all, and no frame was drawn.
- **4:** The run with 1.90 % is the first one, in the same disturbed minute.
- **6:** Measured with the full Stage and line-timed lyrics, so it contains more than the background alone. The planned rate is half of this one.
- **8:** The first round counted gaps up to 17.7 ms and gave 99.6 %. That hid uneven gaps, so the review reopened it. The second round is described below.
- **1:** The time runs from the creation of the process until the picture is ready. "Warm" means that the program had been started before. The first start after booting was not measured.

### 8: Rule for the second round

Written before the second measurement and not changed afterwards.

**Rhythm:** a picture every N refreshes of the display. N is the largest whole number that still gives at least 60 pictures per second: 3 at 180 Hz (60 per second), 2 at 144 Hz (72 per second; 3 would give only 48). A steady 60 per second is impossible at 144 Hz.

**Measured:** 15 seconds of word lyrics, five runs. Each picture gets the number of the display refresh in which its drawing ended. "Singing" means that a word is growing in this picture and the one before.

The condition passes only if **all three** hold for the median of the five runs, and no single run is below 98 % in 2:

1. **Drawing:** 99 % of the pictures are drawn within 8.3 ms. That is half of 16.7 ms; the rest belongs to Windows and the graphics card.
2. **Evenness while singing:** 99 % of the pictures come exactly N refreshes after the one before.
3. **Nothing late:** at a change of lines, 99 % of the pictures come at most N refreshes after the one before. Slint may draw on every refresh there, so earlier ones are allowed.

**Also reported, without influence:** the original wording, 99 % of distances within 16.7 ms while singing. At 180 Hz the right distance is 16.66 ms, so the smallest variation breaks it.

### 8: Result of the second round

**Cause.** The lyrics were started by timers, which know nothing of the display. It refreshes every 5.56 ms, and a picture can only appear with a refresh. Many pictures were finished close to the edge of a refresh, so small delays moved them to another one: they appeared 1, 2, 3 or 4 refreshes apart. Words, background and progress also had separate timers and sometimes drew twice.

**Fix.** A thread waits for the refresh of the display and starts a picture with every third one. Words, background and progress share it. The growing line of text is now kept as one ready picture; before, Slint drew every letter anew for each size.

Five runs each, taking turns. Median, and range in brackets:

| | Before | After | Needed |
|---|---|---|---|
| 1. Drawing, 99 % within | 10.4 ms (5.5 to 11.4) | **3.2 ms** (2.0 to 4.6) | 8.3 ms |
| 2. Exactly 3 refreshes apart while singing | 89.0 % (63.8 to 90.2) | **100 %** (99.86 to 100) | 99 %, no run below 98 % |
| 3. Nothing late at a change of lines | 99.0 % (96.8 to 100) | **100 %** (100 to 100) | 99 % |
| Strict reading, within 16.7 ms | 58.9 % (57.8 to 61.8) | 54.2 % (53.5 to 54.9) | no influence |
| Load of other programs | 9.4 % (8.5 to 12.2) | 11.4 % (9.0 to 12.4) | – |

Of 3,479 gaps while singing, one was not 3 refreshes. The strict reading fails by its nature: the right gap is 16.67 ms, so about half of all pictures are a fraction of a millisecond over it.

**Limits:** the log knows when a picture was finished, not when the panel lit up. Only the 180 Hz display was measured; for 144 Hz only the calculation was tested.

### 10: Text

![Text samples](pictures/text-samples.png)

Hindi, Bengali, Tamil, Arabic, Japanese, Korean, Latin and emoji are joined and shaped correctly in titles, lists and lyrics. Latin, Greek and Cyrillic come from Archivo or from Windows, the other scripts from the fonts of Windows. Slint cuts text at its own box, so upper signs disappear if the box is too low (first group on the right in the picture). The window gives such text more room. Flag emoji appear as letters, as everywhere in Windows.

### 11: Screen reader

We read the window through UI Automation, the interface that Narrator uses. [All 156 elements](measurements/screen-reader.txt) of the song list were there and every control has a name. A row says "Small Hours, Small Boats, Ines Marrow, Paper Lanterns, 2:11", position 5 of 50,000, selected. The song position says "0:01 of 1:52". The keyboard reaches everything we tried, and [the focus is visible](pictures/keyboard-row.png).

### 12: Windows behaviour

Checked by a program that asks the window the same questions as Windows does:

- The maximise button answers as a maximise button. This is what opens the Snap menu. **The menu itself was not opened by hand.**
- All eight edges and corners resize. The smallest size holds. Maximised, it fills exactly the work area.
- A change to 150 % and back keeps size and layout. It was **simulated**; no window was really moved between two monitors.
- **Known fault:** in real full screen the frame keeps an 8-pixel border. The prototype does not use full screen; its full Stage stays inside the window.

## Other values

| | Value | Target | Limit |
|---|---|---|---|
| Playing, Stage as column | 85 MB, 1.24 % | 110 MB, 2 % | 140 MB, 4 % |
| Full Stage with word lyrics | 108 MB, 12.8 % (11.9 to 16.1) | 130 MB, 8 % | 170 MB, 15 % |
| Threads | 20, with lyrics 21 | 20 | 30 |
| Dedicated graphics memory | 26 MB, lyrics 37 MB | – | – |
| Program size | 20.5 MB, one file | 45 MB installed | 70 MB |

**The weakest value is the full lyrics view.** Before the second round it was 14.0 % (13.4 to 14.7, five runs), now 12.8 % (four runs; the fifth was stopped because the computer was busy). The ranges overlap, so this is **no proven improvement**. One of the four runs was over the limit. The target of 8 % is not reachable at this rhythm: Slint's FemtoVG renderer redraws the whole window for every picture. With one plain moving bar in place of the sung line, the program still used about 11 %.

**Nothing else got worse,** by one short run of each build, at the same time:

| | Before | After |
|---|---|---|
| Pictures in 30 s at rest | 0 | 0 |
| Idle | 90.5 MB, 0.0 % | 89.7 MB, 0.0 % |
| Playing | 86.2 MB, 1.87 % | 85.0 MB, 1.98 % |

The planned five runs of these three were postponed by the owner.

## Working with Slint

**Good:** fast scrolling with 50,000 rows, nothing drawn at rest, good accessibility data, a clear separation of design and logic.

**Costs:**
- A changed interface takes 2 to 3 minutes to build in release mode.
- It has no own title area with Snap support and cuts tall scripts. Both needed our own code.
- It cannot select the condensed width of a font or tabular figures. We therefore ship the condensed Archivo as a file of its own; its figures are nearly equal in width.
- It redraws the whole window for each picture and does not know the rhythm of the display. Our own clock supplies that.
- We use one feature marked as unstable, so the version must stay pinned.
- The free licence needs the "About Slint" sign, which is under Menu, About.

## How it was measured

`tools/gate.ps1` runs everything, `tools/measure.ps1` watches from outside, `tools/gate-summary.js` calculates. `tools/compare.ps1` and `tools/compare-summary.js` did the second round of the lyrics. Raw values: [first series](measurements/gate.csv), [repeated lyrics](measurements/gate-repeated.csv), [second round](measurements/lyrics-second-round). In the second round, 41 disturbed runs were repeated. Frame values come from a drawing hook that is only active while measuring. All runs were silent, at volume 0. Nothing else of ours ran, but the computer was not empty, so the ranges are wider than they could be.

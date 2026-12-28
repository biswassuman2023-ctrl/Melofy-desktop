# 01. Technology decisions

**Approved on 27 December 2026 as the working basis for Phase 1.** "Proposed" below means: used in the prototypes, not final. Two decisions are expressly open until the prototypes are reviewed: the interface framework (2) and the audio engine (3). The numbers follow the 18 blueprint topics in [architecture/04](architecture-plan.md#blueprint-at-a-glance).

| # | Topic | Decision | Certainty | Costly to reverse? |
|---|---|---|---|---|
| 1 | Language | Rust | High | Yes |
| 2 | Desktop framework | Slint, after a test | Low to medium | No, by design |
| 3 | Audio engine | Own engine on Symphonia and cpal | High | Partly |
| 4 | Rendering | Draw on change only | High | Yes |
| 5 | Application architecture | Headless core, thin clients | High | Yes |
| 6 | Module boundaries | Packages checked in CI | High | No |
| 7 | Music sources | Provider interface; local and OpenSubsonic in version 1 | High | Yes |
| 8 | State | Commands and versioned snapshots | High | Yes |
| 9 | Storage | SQLite | High | Yes |
| 10 | Caching | One service with budgets | High | No |
| 11 | Desktop integration | Adapters on the `windows` crate | High | No |
| 12 | Design system | Own tokens and components | High | Partly |
| 13 | Security and licensing | Separation policy, no cookies, no executed downloads | High | Yes |
| 14 | Performance | Budgets checked in CI | High | No |
| 15 | Testing | Signal tests and fake providers first | High | No |
| 16 | Packaging | Velopack, signed; Store as second channel | Medium | Partly |
| 17 | Cross-platform | Portable core, Windows ships first | High | No |
| 18 | Melofy Android | Shared formats first | Medium | No |

## 1. Programming language

**Status:** Proposed

- **Context:** the player runs all day, contains real-time audio, and reads files and server answers that nobody can trust.
- **Decision:** Rust for the core, the engine and the app.
- **Reasons:** no pauses for memory clean-up in the audio path; memory safety for decoders and parsers; one executable without a runtime.
- **Rejected:** *C++* offers the same speed without the safety. *C#* and *Kotlin* are productive, but add a runtime and still need native audio code. *TypeScript* needs a browser engine.
- **Consequences:** slower builds and a smaller group of contributors.
- **Would change our mind:** the team that builds Melofy knows C# or Kotlin well and does not want to learn Rust.

## 2. Desktop framework

**Status:** Proposed, to be confirmed by a prototype

- **Context:** Melofy needs its own look, very low idle cost and good text.
- **Decision:** Slint, if it passes [the gate](framework-and-libraries.md#the-gate).
- **Reasons:** stable 1.x series, declarative interface kept apart from the logic, direct use from Rust, suitable licence. **Speed is not a reason:** in a simple [test](framework-and-libraries.md#framework-probes), Slint and egui used the same processor time, and Slint about 15 MB more memory.
- **Rejected for now:** *egui* has limited text support, changes its interface often, and recalculates the layout on each frame. It is the fallback if Slint misses the memory or start-up limits. *GPUI* is young; it is the fallback for drawing or text. *WinUI 3* is Windows only; it is the fallback for accessibility. *Compose* and *web views* use more memory. *Iced* calls itself experimental.
- **Consequences:** an "About Slint" element or badge is required. Slint is a small company, so a dependency on one vendor arises.
- **Would change our mind:** a failed gate, or a change in Slint's licence.

## 3. Audio engine

**Status:** Proposed

- **Context:** gapless playback, crossfade, loudness and correct lyric timing are core quality features.
- **Decision:** own engine with two decks, a decode thread, a ring buffer and a minimal callback. Symphonia decodes, cpal talks to the device.
- **Reasons:** a slow disk or server cannot interrupt the callback; joins can be tested sample by sample.
- **Rejected:** *rodio* decodes on demand of the callback. *FFmpeg* or *libmpv* are complete but large C libraries, with licence conditions and less control over joins. *Media Foundation playback* gives too little control.
- **Consequences:** about the most demanding code in the project. Opus needs a second decoder.
- **Would change our mind:** the signal test for gapless playback does not pass in Phase 1a.

## 4. Rendering approach

**Status:** Proposed

- **Context:** music players waste most energy by redrawing a window in which nothing happens.
- **Decision:** three layers (atmosphere, interface, lyrics) that are drawn only when they change and are visible.
- **Reasons:** the clock is calculated from a reference point, so playback itself does not need frames.
- **Rejected:** a fixed frame rate during playback; drawing everything in one custom GPU scene, which would lose accessibility and text input.
- **Consequences:** each animation must have an end, or a rule for when it stops.
- **Would change our mind:** the framework cannot redraw layers separately. Then the atmosphere is simplified first.

## 5. Application architecture

**Status:** Proposed

- **Context:** media keys, tray, window and tests all control the same player.
- **Decision:** a headless core. Everything else is a client.
- **Reasons:** playback continues without a window, and the interface can be replaced.
- **Rejected:** *state in the interface* is quicker at first and ties everything together later. *A separate background process* protects playback from interface crashes, but doubles the memory and complicates updates.
- **Consequences:** a little more code for messages between core and interface.
- **Would change our mind:** nothing foreseeable. A separate process remains possible later, because the messages already exist.

## 6. Module boundaries

**Status:** Proposed

- **Decision:** the packages in [architecture/05](modules.md), with allowed dependencies checked in CI.
- **Reasons:** rules that only exist in a document are broken without anybody noticing.
- **Rejected:** *one package* gives no protection. *Many small packages* cost build time and attention.
- **Consequences:** moving a type between packages takes some work.
- **Would change our mind:** two packages always change together. Then they are merged.

## 7. Music sources

> **Changed by the owner on 28 December 2026:** YouTube Music becomes the first online source, although its terms do not allow unofficial access. See [ROADMAP.md](ROADMAP.md). The text below is the earlier decision.

**Status:** **Accepted by the owner on 27 December 2026.** Local files and OpenSubsonic form version 1; other authorised providers must be addable independently.

- **Context:** no lawful, open access to the mainstream catalogue exists for an independent app.
- **Decision:** local files first, then OpenSubsonic servers, both behind one provider interface with declared capabilities. No unofficial access to YouTube or any other service.
- **Reasons:** legal, private, works offline, and does not break when a third party changes something.
- **Rejected:** *unofficial YouTube access* is against the terms and excluded by the brief. *The official YouTube player* must stay visible and may not play in the background. *Spotify's interface* is limited to five users without a business agreement. *Own plug-in system* is a security and liability problem.
- **Consequences:** Melofy addresses people who own music or run a server. This must be clear in its description.
- **Would change our mind:** a partner contract with a service.

## 8. State management

**Status:** Proposed

- **Decision:** the core owns all state. Clients send commands and receive unchangeable, versioned snapshots for each area.
- **Reasons:** each fact has one home, and an unchanged version means that nothing needs to be drawn.
- **Rejected:** *shared locked structures* risk blocking the interface. *Streams of events* require every client to rebuild the state correctly. *A single global store* would copy too much.
- **Consequences:** long lists must be requested in sections.
- **Would change our mind:** measurements show that snapshots cost too much. Then only the affected area changes.

## 9. Storage

**Status:** Proposed

- **Decision:** SQLite with write-ahead logging, one writer thread, and FTS5 for search. Secrets go to Windows Credential Manager.
- **Reasons:** transactions, search and a proven file format in one library.
- **Rejected:** *JSON files* are slow and fragile with large libraries. *Key-value stores* have no queries. *A database server* makes no sense on a desktop.
- **Consequences:** migrations must be written and tested with care.
- **Would change our mind:** search quality for languages without spaces is insufficient. Then a separate search index is added.

## 10. Caching

**Status:** Proposed

- **Decision:** one cache service with a budget for each kind and a total that users can see.
- **Reasons:** separate caches grow without anybody noticing.
- **Rejected:** *a cache in every module*; *leaving it to the operating system*, which does not know what is valuable.
- **Consequences:** the first budgets are estimates and will be adjusted.
- **Would change our mind:** only the numbers are open to change.

## 11. Desktop integration

**Status:** Proposed

- **Decision:** one adapter per ability, written with the `windows` crate, with a fake version for tests. Anything visible to others or intrusive is off by default.
- **Rejected:** *souvlaki* for media controls adds a layer that is not needed on a single platform.
- **Consequences:** other platforms need their own adapters.
- **Would change our mind:** a second platform is planned soon. Then portable libraries become more attractive.

## 12. Design system

**Status:** Proposed

- **Decision:** Melofy's own tokens, components and structure, with a persistent Stage for the current song. See [design/06](creative-direction.md).
- **Reasons:** the brief asks for an identity of its own. The Stage closes the gap between a tiny cover and a full-screen overlay.
- **Rejected:** *Fluent Design* throughout would look like a system tool. *A theme system* multiplies the effort of testing.
- **Consequences:** every control must be made accessible by us.
- **Would change our mind:** user tests show that people do not understand the Stage.

## 13. Security and licensing

**Status:** Proposed. **A lawyer should review the licence part.**

- **Decision:** the security rules in the [brief](phase-1-brief.md#security-rules) and the separation policy in [LICENSING.md](../LICENSING.md). The implementation starts in a new repository, by someone or in a session without exposure to the reference source.
- **Reasons:** the reference app is under GPL-3.0, and this study is not a strict clean room.
- **Rejected:** *forking the reference app* is excluded by the brief and would bind Melofy to the GPL.
- **Consequences:** some knowledge must be written down twice.
- **Would change our mind:** legal advice.

## 14. Performance targets

**Status:** Proposed

- **Decision:** the budgets in [benchmarks/02](performance-targets.md) are checked automatically on one fixed computer. Private memory is the main figure, not the working set.
- **Reasons:** the working set can be made to look small without using less memory.
- **Rejected:** *optimising at the end*; *trimming the working set*.
- **Consequences:** a pull request can fail because it is too slow.
- **Would change our mind:** the prototype shows that a budget is unrealistic. The change is then recorded with its reason.

## 15. Testing strategy

**Status:** Proposed

- **Decision:** audio is rendered into memory and compared by samples. Providers share one test suite with recorded answers. The interface is checked by scripted runs with screenshots.
- **Rejected:** *testing by ear*, and *tests against live servers*, because neither gives repeatable results.
- **Consequences:** the test tools must exist before the features.
- **Would change our mind:** screenshot tests fail too often without a real error. Then only key screens keep them.

## 16. Windows packaging and release

**Status:** Proposed

- **Decision:** Velopack for a per-user installer, portable version and updates. Microsoft Store as a second channel. All files signed.
- **Rejected:** *Inno Setup with an own updater* means writing security-critical code. *Store only* ties releases to a review.
- **Consequences:** a certificate costs money and requires proof of identity.
- **Not verified:** price and availability of a certificate for individuals in India.
- **Would change our mind:** no affordable certificate. Then the Store comes first.

## 17. Cross-platform strategy

**Status:** Proposed

- **Decision:** the core stays free of Windows types and is tested on Linux in CI. Only Windows is released.
- **Rejected:** *three platforms at once* triples the integration work. *Windows only, everywhere* would make a later change expensive.
- **Consequences:** small additional effort from the first week.
- **Would change our mind:** clear demand from users.

## 18. Melofy Android integration

**Status:** Proposed. **Must be checked against the Android project, which was not opened.**

- **Decision:** a shared, versioned export format first. A shared server or local pairing later. No cloud accounts for now.
- **Reasons:** useful without operating costs; stable IDs and change times keep all routes open.
- **Rejected:** *cloud sync first* brings costs and data-protection duties. *Shared code first* ties two apps together before the need is proven.
- **Consequences:** the Android app must also learn the format.
- **Would change our mind:** the data model or music source of the Android app does not fit.

## Decisions for the owner

| Question | Needed by |
|---|---|
| Is a player for owned and self-hosted music the right product? (7) | Before Phase 1 |
| Where does Melofy Android get its music? (7, 18) | Before Phase 1 |
| Will Melofy be open source, free, or paid? (13, 16) | Before the first public build |
| Who reviews the legal points? (13) | Before the first public build |

# Dependencies and licences

Made by `node tools/licences.js` from `cargo metadata` for Windows. 410 outside packages in all: 58 in the engine, 128 in the console player, 355 in the window program. The rest is used only to build or test.

- Packages outside the allowed list: **mp3lame-encoder 0.3.0** (LGPL-3.0, lab only), **mp3lame-sys 0.2.1** (LGPL-3.0, lab only)
- Packages that do not come from crates.io: none
- Interface packages in the engine: none

## Font

| Font | Version | Licence | Used in |
|---|---|---|---|
| Archivo Regular, Archivo Condensed SemiBold | 2.001 | SIL Open Font License 1.1, no reserved name ([text](../crates/melofy-ui/fonts/OFL.txt)) | window |

Unchanged files of the Archivo project. Source and checksums: [DECISIONS.md](../docs/DECISIONS.md#font). The licence text is shipped as `dist/licences/Archivo-OFL.txt`.

## Packages

| Licence used | Packages |
|---|---|
| MIT | 268 |
| Apache-2.0 | 51 |
| Unicode-3.0 | 27 |
| MPL-2.0 | 14 |
| BSD-3-Clause | 13 |
| Slint royalty-free, with the "About Slint" element | 13 |
| Zlib | 7 |
| Unlicense | 4 |
| BSD-2-Clause | 3 |
| 0BSD | 2 |
| BSL-1.0 | 2 |
| Apache-2.0 and MIT | 1 |
| CC0-1.0 | 1 |
| ISC | 1 |
| MIT and Unicode-3.0 | 1 |

| Package | Version | Stated licence | Used in |
|---|---|---|---|
| accesskit | 0.25.2 | MIT OR Apache-2.0 | window |
| accesskit_consumer | 0.39.3 | MIT OR Apache-2.0 | window |
| accesskit_windows | 0.35.3 | MIT OR Apache-2.0 | window |
| accesskit_winit | 0.34.3 | Apache-2.0 | window |
| adler2 | 2.0.1 | 0BSD OR MIT OR Apache-2.0 | player |
| aho-corasick | 1.1.5 | Unlicense OR MIT | build or test |
| allocator-api2 | 0.2.22 | MIT OR Apache-2.0 | window |
| annotate-snippets | 0.12.18 | MIT OR Apache-2.0 | window |
| anstyle | 1.0.15 | MIT OR Apache-2.0 | window |
| aotuv_lancer_vorbis_sys | 0.1.6 | BSD-3-Clause | lab only |
| arboard | 3.7.0 | MIT OR Apache-2.0 | window |
| arrayref | 0.3.9 | BSD-2-Clause | window |
| arrayvec | 0.7.9 | MIT OR Apache-2.0 | window |
| ash | 0.38.0+1.3.281 | MIT OR Apache-2.0 | window |
| audio-codec-algorithms | 0.8.1 | 0BSD OR Apache-2.0 | engine |
| audioadapter | 5.0.0 | MIT OR Apache-2.0 | engine |
| audioadapter-buffers | 5.2.0 | MIT OR Apache-2.0 | engine |
| audioadapter-sample | 5.2.0 | MIT OR Apache-2.0 | engine |
| autocfg | 1.5.2 | Apache-2.0 OR MIT | lab only |
| base64 | 0.23.1 | MIT OR Apache-2.0 | player |
| base64ct | 1.8.3 | Apache-2.0 OR MIT | player |
| bincode | 2.0.1 | MIT | window |
| bindgen | 0.73.2 | BSD-3-Clause | build or test |
| bit-set | 0.10.0 | Apache-2.0 OR MIT | window |
| bit-vec | 0.9.1 | Apache-2.0 OR MIT | window |
| bitflags | 2.13.2 | MIT OR Apache-2.0 | engine |
| block-buffer | 0.10.4 | MIT OR Apache-2.0 | lab only |
| block-buffer | 0.12.3 | MIT OR Apache-2.0 | player |
| borsh | 1.9.0 | MIT OR Apache-2.0 | window |
| built | 0.7.7 | MIT | lab only |
| by_address | 1.2.1 | MIT OR Apache-2.0 | window |
| bytemuck | 1.25.2 | Zlib OR Apache-2.0 OR MIT | engine |
| bytemuck_derive | 1.12.1 | Zlib OR Apache-2.0 OR MIT | engine |
| byteorder | 1.5.1 | Unlicense OR MIT | player |
| byteorder-lite | 0.1.0 | Unlicense OR MIT | window |
| bytes | 1.12.2 | MIT | player |
| cc | 1.16.0 | MIT OR Apache-2.0 | lab only |
| cexpr | 0.6.0 | Apache-2.0/MIT | build or test |
| cfg_aliases | 0.2.2 | MIT | build or test |
| cfg-if | 1.0.5 | MIT OR Apache-2.0 | player |
| chrono | 0.4.46 | MIT OR Apache-2.0 | window |
| clang-sys | 1.9.1 | Apache-2.0 | build or test |
| clipboard-win | 5.5.1 | BSL-1.0 | window |
| clru | 0.6.3 | MIT | window |
| cmake | 0.1.58 | MIT OR Apache-2.0 | lab only |
| codespan-reporting | 0.13.1 | Apache-2.0 | window |
| color_quant | 1.1.0 | MIT | window |
| const-field-offset | 0.2.1 | MIT OR Apache-2.0 | window |
| const-field-offset-macro | 0.2.1 | MIT OR Apache-2.0 | window |
| const-oid | 0.10.3 | Apache-2.0 OR MIT | player |
| convert_case | 0.10.0 | MIT | window |
| countme | 3.0.1 | MIT OR Apache-2.0 | window |
| cpal | 0.18.2 | Apache-2.0 | engine |
| crc | 3.4.0 | MIT OR Apache-2.0 | lab only |
| crc-catalog | 2.5.0 | MIT OR Apache-2.0 | lab only |
| crc32fast | 1.5.6 | MIT OR Apache-2.0 | player |
| critical-section | 1.2.0 | MIT OR Apache-2.0 | window |
| crossbeam-channel | 0.5.17 | MIT OR Apache-2.0 | window |
| crossbeam-deque | 0.8.8 | MIT OR Apache-2.0 | window |
| crossbeam-epoch | 0.9.21 | MIT OR Apache-2.0 | window |
| crossbeam-utils | 0.8.23 | MIT OR Apache-2.0 | window |
| crypto-common | 0.1.7 | MIT OR Apache-2.0 | lab only |
| crypto-common | 0.2.2 | MIT OR Apache-2.0 | player |
| cursor-icon | 1.2.0 | MIT OR Apache-2.0 OR Zlib | window |
| dasp_sample | 0.11.0 | MIT OR Apache-2.0 | engine |
| data-encoding | 2.11.1 | MIT | player |
| data-url | 0.3.2 | MIT OR Apache-2.0 | window |
| der | 0.8.3 | Apache-2.0 OR MIT | player |
| derive_more | 2.1.1 | MIT | window |
| derive_more-impl | 2.1.1 | MIT | window |
| digest | 0.10.7 | MIT OR Apache-2.0 | lab only |
| digest | 0.11.3 | MIT OR Apache-2.0 | player |
| displaydoc | 0.2.7 | MIT OR Apache-2.0 | player |
| document-features | 0.2.12 | MIT OR Apache-2.0 | window |
| dpi | 0.1.2 | Apache-2.0 AND MIT | window |
| either | 1.19.0 | MIT OR Apache-2.0 | window |
| equivalent | 1.0.3 | Apache-2.0 OR MIT | window |
| errno | 0.3.15 | MIT OR Apache-2.0 | lab only |
| error-code | 3.4.1 | BSL-1.0 | window |
| euclid | 0.22.14 | MIT OR Apache-2.0 | window |
| extended | 0.1.0 | MIT | engine |
| fallible-iterator | 0.3.0 | MIT/Apache-2.0 | window |
| fallible-streaming-iterator | 0.1.9 | MIT/Apache-2.0 | window |
| fdeflate | 0.3.7 | MIT OR Apache-2.0 | window |
| femtovg | 0.28.0 | MIT OR Apache-2.0 | window |
| field-offset | 0.3.7 | MIT OR Apache-2.0 | window |
| filetime | 0.2.30 | MIT/Apache-2.0 | build or test |
| find-msvc-tools | 0.1.18 | MIT OR Apache-2.0 | lab only |
| fixed_decimal | 0.7.3 | Unicode-3.0 | window |
| flacenc | 0.5.1 | Apache-2.0 | lab only |
| flate2 | 1.1.11 | MIT OR Apache-2.0 | player |
| float-cmp | 0.9.0 | MIT | window |
| fnv | 1.0.7 | Apache-2.0 / MIT | window |
| foldhash | 0.2.0 | Zlib | window |
| font-types | 0.12.7 | MIT OR Apache-2.0 | window |
| fontdb | 0.24.0 | MIT | window |
| fontique | 0.12.0 | Apache-2.0 OR MIT | window |
| form_urlencoded | 1.2.3 | MIT OR Apache-2.0 | player |
| generic-array | 0.14.7 | MIT | lab only |
| getrandom | 0.4.4 | MIT OR Apache-2.0 | player |
| gif | 0.14.2 | MIT OR Apache-2.0 | window |
| gl_generator | 0.14.0 | Apache-2.0 | build or test |
| glob | 0.3.4 | MIT OR Apache-2.0 | build or test |
| glow | 0.18.0 | MIT OR Apache-2.0 OR Zlib | window |
| glutin | 0.32.3 | Apache-2.0 | window |
| glutin_egl_sys | 0.7.1 | Apache-2.0 | window |
| glutin_wgl_sys | 0.6.1 | Apache-2.0 | window |
| glutin-winit | 0.5.0 | MIT | window |
| gpu-allocator | 0.28.0 | MIT OR Apache-2.0 | window |
| half | 2.7.1 | MIT OR Apache-2.0 | window |
| harfrust | 0.12.0 | MIT | window |
| hash32 | 0.3.1 | MIT OR Apache-2.0 | lab only |
| hashbrown | 0.14.5 | MIT OR Apache-2.0 | window |
| hashbrown | 0.16.1 | MIT OR Apache-2.0 | window |
| hashbrown | 0.17.2 | MIT OR Apache-2.0 | window |
| hashlink | 0.12.3 | MIT OR Apache-2.0 | window |
| heapless | 0.8.0 | MIT OR Apache-2.0 | lab only |
| heck | 0.5.0 | MIT OR Apache-2.0 | window |
| htmlparser | 0.2.1 | MIT OR Apache-2.0 | window |
| http | 1.6.0 | MIT OR Apache-2.0 | player |
| httparse | 1.10.1 | MIT OR Apache-2.0 | player |
| hybrid-array | 0.4.16 | MIT OR Apache-2.0 | player |
| i-slint-backend-selector | 1.19.1 | GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0 | window |
| i-slint-backend-testing | 1.19.1 | GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0 | window |
| i-slint-backend-winit | 1.19.1 | GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0 | window |
| i-slint-common | 1.19.1 | GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0 | window |
| i-slint-compiler | 1.19.1 | GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0 | window |
| i-slint-core | 1.19.1 | GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0 | window |
| i-slint-core-macros | 1.19.1 | GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0 | window |
| i-slint-renderer-femtovg | 1.19.1 | GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0 | window |
| i-slint-renderer-skia | 1.19.1 | GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0 | window |
| i-slint-renderer-software | 1.19.1 | GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0 | window |
| icu_collections | 2.4.0 | Unicode-3.0 | player |
| icu_decimal | 2.4.0 | Unicode-3.0 | window |
| icu_decimal_data | 2.4.0 | Unicode-3.0 | window |
| icu_locale_core | 2.4.0 | Unicode-3.0 | player |
| icu_locale_fallback | 2.4.0 | Unicode-3.0 | window |
| icu_locale_fallback_data | 2.4.0 | Unicode-3.0 | window |
| icu_normalizer | 2.4.0 | Unicode-3.0 | player |
| icu_normalizer_data | 2.4.0 | Unicode-3.0 | player |
| icu_plurals | 2.4.0 | Unicode-3.0 | window |
| icu_plurals_data | 2.4.0 | Unicode-3.0 | window |
| icu_properties | 2.4.0 | Unicode-3.0 | player |
| icu_properties_data | 2.4.0 | Unicode-3.0 | player |
| icu_provider | 2.4.0 | Unicode-3.0 | player |
| icu_segmenter | 2.4.0 | Unicode-3.0 | window |
| icu_segmenter_data | 2.4.0 | Unicode-3.0 | window |
| idna | 1.1.0 | MIT OR Apache-2.0 | player |
| idna_adapter | 1.2.2 | Apache-2.0 OR MIT | player |
| image | 0.25.10 | MIT OR Apache-2.0 | window |
| image-webp | 0.2.5 | MIT OR Apache-2.0 | window |
| imagesize | 0.15.0 | MIT | window |
| imgref | 1.12.3 | CC0-1.0 OR Apache-2.0 | window |
| indexmap | 2.15.0 | Apache-2.0 OR MIT | window |
| itertools | 0.15.0 | MIT OR Apache-2.0 | window |
| itoa | 1.0.19 | MIT OR Apache-2.0 | player |
| jobserver | 0.1.36 | MIT OR Apache-2.0 | lab only |
| keyboard-types | 0.8.3 | MIT OR Apache-2.0 | window |
| khronos_api | 3.1.0 | Apache-2.0 | build or test |
| kurbo | 0.13.2 | Apache-2.0 OR MIT | window |
| lazy_static | 1.5.1 | MIT OR Apache-2.0 | engine |
| libc | 0.2.192 | MIT OR Apache-2.0 | build or test |
| libloading | 0.8.9 | ISC | window |
| libm | 0.2.16 | MIT | engine |
| libsqlite3-sys | 0.41.0 | MIT | window |
| linebender_resource_handle | 0.1.1 | Apache-2.0 OR MIT | window |
| litemap | 0.8.3 | Unicode-3.0 | player |
| litrs | 1.1.0 | MIT OR Apache-2.0 | window |
| lock_api | 0.4.14 | MIT OR Apache-2.0 | window |
| lofty | 0.26.0 | MIT OR Apache-2.0 | player |
| lofty_attr | 0.14.0 | MIT OR Apache-2.0 | player |
| log | 0.4.35 | MIT OR Apache-2.0 | engine |
| lyon_algorithms | 1.0.22 | MIT OR Apache-2.0 | window |
| lyon_extra | 1.1.0 | MIT OR Apache-2.0 | window |
| lyon_geom | 1.0.20 | MIT OR Apache-2.0 | window |
| lyon_path | 1.0.19 | MIT OR Apache-2.0 | window |
| md-5 | 0.10.6 | MIT OR Apache-2.0 | lab only |
| md-5 | 0.11.0 | MIT OR Apache-2.0 | player |
| memchr | 2.8.4 | Unlicense OR MIT | player |
| memmap2 | 0.9.12 | MIT OR Apache-2.0 | window |
| memoffset | 0.9.1 | MIT | window |
| minimal-lexical | 0.2.1 | MIT/Apache-2.0 | build or test |
| miniz_oxide | 0.8.9 | MIT OR Zlib OR Apache-2.0 | window |
| miniz_oxide | 0.9.1 | MIT OR Zlib OR Apache-2.0 | player |
| moxcms | 0.8.2 | BSD-3-Clause OR Apache-2.0 | window |
| mp3lame-encoder | 0.3.0 | LGPL-3.0 | lab only |
| mp3lame-sys | 0.2.1 | LGPL-3.0 | lab only |
| muda | 0.21.2 | Apache-2.0 OR MIT | window |
| naga | 30.0.2 | MIT OR Apache-2.0 | window |
| naga-types | 30.0.2 | MIT OR Apache-2.0 | window |
| native-tls | 0.2.18 | MIT OR Apache-2.0 | player |
| natord | 1.0.9 | MIT | window |
| nom | 7.1.3 | MIT | build or test |
| num_enum | 0.7.6 | BSD-3-Clause OR MIT OR Apache-2.0 | window |
| num_enum_derive | 0.7.6 | BSD-3-Clause OR MIT OR Apache-2.0 | window |
| num-complex | 0.4.6 | MIT OR Apache-2.0 | engine |
| num-integer | 0.1.47 | MIT OR Apache-2.0 | engine |
| num-traits | 0.2.19 | MIT OR Apache-2.0 | engine |
| ogg | 0.9.2 | BSD-3-Clause | lab only |
| ogg_next_sys | 0.1.5 | BSD-3-Clause | lab only |
| ogg_pager | 0.8.0 | MIT OR Apache-2.0 | player |
| once_cell | 1.21.4 | MIT OR Apache-2.0 | window |
| opus | 0.4.0 | MIT/Apache-2.0 | lab only |
| opusic-sys | 0.7.9 | BSD-3-Clause | lab only |
| ordered-float | 5.5.1 | MIT | window |
| parking_lot | 0.12.5 | MIT OR Apache-2.0 | window |
| parking_lot_core | 0.9.12 | MIT OR Apache-2.0 | window |
| parlance | 0.1.2 | Apache-2.0 OR MIT | window |
| parley | 0.12.0 | Apache-2.0 OR MIT | window |
| parley_data | 0.12.0 | Apache-2.0 OR MIT | window |
| parley_emoji | 0.12.0 | MIT | window |
| parley_engine | 0.12.0 | Apache-2.0 OR MIT | window |
| paste | 1.0.15 | MIT OR Apache-2.0 | player |
| pem-rfc7468 | 1.0.0 | Apache-2.0 OR MIT | player |
| percent-encoding | 2.3.2 | MIT OR Apache-2.0 | player |
| pico-args | 0.5.0 | MIT | window |
| pin-project | 1.2.0 | Apache-2.0 OR MIT | window |
| pin-project-internal | 1.2.0 | Apache-2.0 OR MIT | window |
| pin-project-lite | 0.2.19 | Apache-2.0 OR MIT | window |
| pin-utils | 0.1.1 | MIT OR Apache-2.0 | window |
| pin-weak | 1.1.0 | MIT | window |
| pkg-config | 0.3.34 | MIT OR Apache-2.0 | build or test |
| png | 0.18.1 | MIT OR Apache-2.0 | window |
| polycool | 0.4.0 | MIT OR Apache-2.0 | window |
| portable-atomic | 1.15.0 | Apache-2.0 OR MIT | window |
| potential_utf | 0.1.6 | Unicode-3.0 | player |
| presser | 0.3.1 | MIT OR Apache-2.0 | window |
| prettyplease | 0.3.1 | MIT OR Apache-2.0 | build or test |
| primal-check | 0.3.4 | MIT OR Apache-2.0 | engine |
| proc-macro-crate | 3.5.0 | MIT OR Apache-2.0 | window |
| proc-macro2 | 1.0.112 | MIT OR Apache-2.0 | engine |
| profiling | 1.0.18 | MIT OR Apache-2.0 | window |
| pulldown-cmark | 0.13.6 | MIT | window |
| pxfm | 0.2.4 | BSD-3-Clause OR Apache-2.0 | window |
| quick-error | 2.0.1 | MIT/Apache-2.0 | window |
| quote | 1.0.47 | MIT OR Apache-2.0 | engine |
| range-alloc | 0.1.5 | MIT OR Apache-2.0 | window |
| raw-window-handle | 0.6.2 | MIT OR Apache-2.0 OR Zlib | window |
| rayon | 1.12.0 | MIT OR Apache-2.0 | window |
| rayon-core | 1.13.0 | MIT OR Apache-2.0 | window |
| read-fonts | 0.41.0 | MIT OR Apache-2.0 | window |
| read-fonts | 0.47.0 | MIT OR Apache-2.0 | window |
| realfft | 3.5.1 | MIT | engine |
| regex | 1.13.2 | MIT OR Apache-2.0 | build or test |
| regex-automata | 0.4.19 | MIT OR Apache-2.0 | build or test |
| regex-lite | 0.1.9 | MIT OR Apache-2.0 | engine |
| regex-syntax | 0.8.12 | MIT OR Apache-2.0 | build or test |
| renderdoc-sys | 1.1.0 | MIT OR Apache-2.0 | window |
| resvg | 0.49.0 | Apache-2.0 OR MIT | window |
| rgb | 0.8.53 | MIT | window |
| rowan | 0.17.0 | MIT OR Apache-2.0 | window |
| roxmltree | 0.21.3 | MIT OR Apache-2.0 | window |
| rspolib | 0.1.2 | MIT | window |
| rtrb | 0.4.1 | MIT OR Apache-2.0 | engine |
| rubato | 5.1.1 | MIT OR Apache-2.0 | engine |
| rusqlite | 0.44.0 | MIT | window |
| rustc_version | 0.4.1 | MIT OR Apache-2.0 | build or test |
| rustc-hash | 1.1.0 | Apache-2.0/MIT | window |
| rustc-hash | 2.1.5 | Apache-2.0 OR MIT | build or test |
| rustfft | 6.4.1 | MIT OR Apache-2.0 | engine |
| rustls-pki-types | 1.16.0 | MIT OR Apache-2.0 | player |
| rustversion | 1.0.23 | MIT OR Apache-2.0 | window |
| rusty-opus | 1.2.3 | BSD-3-Clause | engine |
| schannel | 0.1.31 | MIT | player |
| scoped-tls-hkt | 0.1.5 | MIT/Apache-2.0 | window |
| scopeguard | 1.2.0 | MIT OR Apache-2.0 | window |
| semver | 1.0.28 | MIT OR Apache-2.0 | build or test |
| seq-macro | 0.3.6 | MIT OR Apache-2.0 | lab only |
| serde | 1.0.230 | MIT OR Apache-2.0 | player |
| serde_core | 1.0.230 | MIT OR Apache-2.0 | player |
| serde_derive | 1.0.230 | MIT OR Apache-2.0 | player |
| serde_json | 1.0.157 | MIT OR Apache-2.0 | player |
| serde_spanned | 1.1.3 | MIT OR Apache-2.0 | build or test |
| shlex | 2.0.1 | MIT OR Apache-2.0 | lab only |
| simd-adler32 | 0.3.10 | MIT | player |
| simplecss | 0.2.2 | Apache-2.0 OR MIT | window |
| siphasher | 1.0.6 | MIT OR Apache-2.0 | window |
| skia-bindings | 0.157.0 | MIT | window |
| skia-safe | 0.157.0 | MIT | window |
| skrifa | 0.44.0 | MIT OR Apache-2.0 | window |
| skrifa | 0.50.0 | MIT OR Apache-2.0 | window |
| slab | 0.4.12 | MIT | window |
| slint | 1.19.1 | GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0 | window |
| slint-build | 1.19.1 | GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0 | build or test |
| slint-macros | 1.19.1 | GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0 | window |
| slotmap | 1.1.1 | Zlib | window |
| smallvec | 1.16.7 | MIT OR Apache-2.0 | engine |
| smol_str | 0.2.2 | MIT OR Apache-2.0 | window |
| smol_str | 0.3.7 | MIT OR Apache-2.0 | window |
| snafu | 0.8.9 | MIT OR Apache-2.0 | window |
| snafu-derive | 0.8.9 | MIT OR Apache-2.0 | window |
| softbuffer | 0.4.8 | MIT OR Apache-2.0 | window |
| spin_on | 0.1.1 | Apache-2.0 OR MIT | window |
| spirv | 0.4.0+sdk-1.4.341.0 | Apache-2.0 | window |
| stable_deref_trait | 1.2.1 | MIT OR Apache-2.0 | player |
| static_assertions | 1.1.0 | MIT OR Apache-2.0 | window |
| strength_reduce | 0.2.4 | MIT OR Apache-2.0 | engine |
| strict-num | 0.1.1 | MIT | window |
| strum | 0.28.0 | MIT | window |
| strum_macros | 0.28.0 | MIT | window |
| svgtypes | 0.16.2 | Apache-2.0 OR MIT | window |
| swash | 0.2.11 | Apache-2.0 OR MIT | window |
| symphonia | 0.6.1 | MPL-2.0 | engine |
| symphonia-bundle-flac | 0.6.1 | MPL-2.0 | engine |
| symphonia-bundle-mp3 | 0.6.1 | MPL-2.0 | engine |
| symphonia-codec-aac | 0.6.1 | MPL-2.0 | engine |
| symphonia-codec-alac | 0.6.1 | MPL-2.0 | engine |
| symphonia-codec-pcm | 0.6.1 | MPL-2.0 | engine |
| symphonia-codec-vorbis | 0.6.1 | MPL-2.0 | engine |
| symphonia-common | 0.6.1 | MPL-2.0 | engine |
| symphonia-core | 0.6.1 | MPL-2.0 | engine |
| symphonia-format-isomp4 | 0.6.1 | MPL-2.0 | engine |
| symphonia-format-mkv | 0.6.1 | MPL-2.0 | engine |
| symphonia-format-ogg | 0.6.1 | MPL-2.0 | engine |
| symphonia-format-riff | 0.6.1 | MPL-2.0 | engine |
| symphonia-metadata | 0.6.1 | MPL-2.0 | engine |
| syn | 2.0.119 | MIT OR Apache-2.0 | engine |
| syn | 3.0.10 | MIT OR Apache-2.0 | engine |
| synstructure | 0.14.0 | MIT | player |
| sys-locale | 0.3.2 | MIT OR Apache-2.0 | window |
| taffy | 0.15.1 | MIT | window |
| tar | 0.4.47 | MIT OR Apache-2.0 | build or test |
| text-size | 1.1.1 | MIT OR Apache-2.0 | window |
| thiserror | 2.0.24 | MIT OR Apache-2.0 | window |
| thiserror-impl | 2.0.24 | MIT OR Apache-2.0 | window |
| tiny-skia | 0.12.0 | BSD-3-Clause | window |
| tiny-skia-path | 0.12.0 | BSD-3-Clause | window |
| tinystr | 0.8.5 | Unicode-3.0 | player |
| tinyvec | 1.13.3 | Zlib OR Apache-2.0 OR MIT | window |
| toml | 1.2.3+spec-1.1.0 | MIT OR Apache-2.0 | build or test |
| toml_datetime | 1.1.3+spec-1.1.0 | MIT OR Apache-2.0 | window |
| toml_edit | 0.25.22+spec-1.1.0 | MIT OR Apache-2.0 | window |
| toml_parser | 1.1.7+spec-1.1.0 | MIT OR Apache-2.0 | window |
| toml_writer | 1.2.0+spec-1.1.0 | MIT OR Apache-2.0 | window |
| tracing | 0.1.45 | MIT | window |
| tracing-attributes | 0.1.32 | MIT | window |
| tracing-core | 0.1.37 | MIT | window |
| transpose | 0.2.3 | MIT OR Apache-2.0 | engine |
| typed-index-collections | 3.5.0 | MIT OR Apache-2.0 | window |
| typenum | 1.20.1 | MIT OR Apache-2.0 | player |
| unicase | 2.10.0 | MIT OR Apache-2.0 | window |
| unicode-bidi | 0.3.18 | MIT OR Apache-2.0 | window |
| unicode-ident | 1.0.27 | (MIT OR Apache-2.0) AND Unicode-3.0 | engine |
| unicode-linebreak | 0.1.5 | Apache-2.0 | window |
| unicode-script | 0.5.9 | MIT OR Apache-2.0 | window |
| unicode-segmentation | 1.14.0 | MIT OR Apache-2.0 | window |
| unicode-vo | 0.1.0 | MIT/Apache-2.0 | window |
| unicode-width | 0.2.3 | MIT OR Apache-2.0 | window |
| unicode-xid | 0.2.6 | MIT OR Apache-2.0 | window |
| unty | 0.0.4 | MIT OR Apache-2.0 | window |
| ureq | 3.6.1 | MIT OR Apache-2.0 | player |
| ureq-proto | 0.7.3 | MIT OR Apache-2.0 | player |
| url | 2.5.9 | MIT OR Apache-2.0 | player |
| usvg | 0.49.0 | Apache-2.0 OR MIT | window |
| utf_types | 1.0.0 | Apache-2.0 OR MIT | player |
| utf8_iter | 1.1.0 | Apache-2.0 OR MIT | player |
| utf8-zero | 0.8.1 | MIT OR Apache-2.0 | player |
| uuid | 1.30.0 | Apache-2.0 OR MIT | window |
| vcpkg | 0.2.15 | MIT/Apache-2.0 | build or test |
| version_check | 0.9.5 | MIT/Apache-2.0 | lab only |
| visibility | 0.1.1 | Zlib OR MIT OR Apache-2.0 | engine |
| vorbis_rs | 0.5.6 | BSD-3-Clause | lab only |
| vtable | 0.5.1 | MIT OR Apache-2.0 | window |
| vtable-macro | 0.5.1 | MIT OR Apache-2.0 | window |
| webbrowser | 1.2.9 | MIT OR Apache-2.0 | window |
| weezl | 0.1.12 | MIT OR Apache-2.0 | window |
| wgpu | 30.0.2 | MIT OR Apache-2.0 | window |
| wgpu-core | 30.0.2 | MIT OR Apache-2.0 | window |
| wgpu-core-deps-windows-linux-android | 30.0.2 | MIT OR Apache-2.0 | window |
| wgpu-hal | 30.0.2 | MIT OR Apache-2.0 | window |
| wgpu-naga-bridge | 30.0.2 | MIT OR Apache-2.0 | window |
| wgpu-types | 30.0.2 | MIT OR Apache-2.0 | window |
| windowfunctions | 0.1.1 | MIT | engine |
| windows | 0.62.2 | MIT OR Apache-2.0 | engine |
| windows_x86_64_gnu | 0.52.6 | MIT OR Apache-2.0 | window |
| windows-collections | 0.3.2 | MIT OR Apache-2.0 | engine |
| windows-core | 0.62.2 | MIT OR Apache-2.0 | engine |
| windows-future | 0.3.2 | MIT OR Apache-2.0 | engine |
| windows-implement | 0.60.2 | MIT OR Apache-2.0 | engine |
| windows-interface | 0.59.3 | MIT OR Apache-2.0 | engine |
| windows-link | 0.2.1 | MIT OR Apache-2.0 | engine |
| windows-numerics | 0.3.1 | MIT OR Apache-2.0 | engine |
| windows-result | 0.4.1 | MIT OR Apache-2.0 | engine |
| windows-strings | 0.5.1 | MIT OR Apache-2.0 | engine |
| windows-sys | 0.52.0 | MIT OR Apache-2.0 | window |
| windows-sys | 0.61.2 | MIT OR Apache-2.0 | window |
| windows-targets | 0.52.6 | MIT OR Apache-2.0 | window |
| windows-threading | 0.2.1 | MIT OR Apache-2.0 | engine |
| winit | 0.30.13 | Apache-2.0 | window |
| winnow | 1.0.5 | MIT | window |
| winresource | 0.1.34 | MIT | build or test |
| writeable | 0.6.4 | Unicode-3.0 | player |
| xml-rs | 0.8.29 | MIT | build or test |
| xmlwriter | 0.1.0 | MIT | window |
| yazi | 0.2.2 | Apache-2.0 OR MIT | window |
| yoke | 0.8.4 | Unicode-3.0 | player |
| yoke-derive | 0.8.4 | Unicode-3.0 | player |
| zeno | 0.3.3 | Apache-2.0 OR MIT | window |
| zerocopy | 0.8.66 | BSD-2-Clause OR Apache-2.0 OR MIT | window |
| zerocopy-derive | 0.8.66 | BSD-2-Clause OR Apache-2.0 OR MIT | window |
| zerofrom | 0.1.8 | Unicode-3.0 | player |
| zerofrom-derive | 0.1.8 | Unicode-3.0 | player |
| zeroize | 1.9.2 | Apache-2.0 OR MIT | player |
| zerotrie | 0.2.5 | Unicode-3.0 | player |
| zerovec | 0.11.9 | Unicode-3.0 | player |
| zerovec-derive | 0.11.7 | Unicode-3.0 | player |
| zlib-rs | 0.6.10 | Zlib | player |
| zmij | 1.0.23 | MIT | player |
| zune-core | 0.5.6 | MIT OR Apache-2.0 OR Zlib | window |
| zune-jpeg | 0.5.19 | MIT OR Apache-2.0 OR Zlib | window |

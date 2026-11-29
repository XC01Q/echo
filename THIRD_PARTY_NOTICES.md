# Third-Party Notices — Echo AI

Echo AI (`v0.4.0`) is open-source software licensed under the **MIT License** (see [`LICENSE`](./LICENSE)).

> **Copyright Holder Placeholder Note:** Echo AI's root `LICENSE` currently attributes copyright to `Echo AI Contributors`. Maintainers should update this placeholder only if designating a specific legal individual or organization prior to formal distribution.

> **Independent Client & Trademark Disclaimer:** Echo AI is an independent open-source project and is **not** affiliated with, endorsed by, sponsored by, or officially connected to Google LLC. "Google", "Gemini", "Gemini Live API", and "Google AI Studio" are trademarks of Google LLC. Echo AI connects to the official public Gemini API using user-supplied API keys and does **not** distribute Gemini model weights or proprietary Google SDK binaries.

This file provides copyright attributions, license identifiers, source-availability notices, and preserved third-party notices for all third-party libraries, fonts, icons, and embedded software used by Echo AI. Dependency inventories were generated directly from `cargo metadata --format-version 1`, `Cargo.lock`, `package-lock.json`, and installed packages in `node_modules/` (updated **2026-11-30** for `v0.4.0` additions).

For the full compatibility analysis, license comparison (MIT vs. Apache-2.0 vs. GPL-3.0 vs. AGPL-3.0), and Google Gemini API Terms compliance review, see [`docs/LICENSE_AUDIT.md`](./docs/LICENSE_AUDIT.md).

---

## 1. External Optional Runtime Components (`v0.3.0` Hybrid Mode — User-Installed)

Echo AI does **not** bundle or redistribute `whisper.cpp` binaries or OpenAI Whisper model weights inside the application installer. When a user opts into Hybrid Mode and installs `whisper-server` / `whisper-cli` or downloads official `ggerganov/whisper.cpp` GGML `.bin` models, the following upstream MIT licenses apply:

### 1.1 whisper.cpp (`whisper-server` / `whisper-cli`)

- **Upstream Repository:** <https://github.com/ggml-org/whisper.cpp> (legacy path: <https://github.com/ggerganov/whisper.cpp>)
- **License:** `MIT`

```text
MIT License

Copyright (c) 2023-2024 The ggml authors
Copyright (c) 2022-2023 Georgi Gerganov

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

### 1.2 OpenAI Whisper Models (GGML `.bin` Weights)

- **Upstream Repository:** <https://github.com/openai/whisper> (GGML conversions at <https://huggingface.co/ggerganov/whisper.cpp>)
- **License:** `MIT`

```text
MIT License

Copyright (c) 2022 OpenAI

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

### 1.3 Local LLM Inference Runtimes (`llama.cpp` / `Ollama` — `v0.4.0` Offline Mode, User-Installed)

Echo AI does **not** bundle or redistribute `llama.cpp`, `Ollama`, `LM Studio`, or GGUF model weights inside the application installer. When you opt into Offline Mode and install `llama.cpp` (`llama-server`) or `Ollama`, or download GGUF models, upstream licenses apply:
- **`llama.cpp` (`llama-server`):** <https://github.com/ggml-org/llama.cpp> — `MIT` License (`Copyright (c) 2023-2024 The ggml authors`)
- **`Ollama`:** <https://github.com/ollama/ollama> — `MIT` License (`Copyright (c) Ollama`)
- **Curated GGUF Models:** Subject to each model's upstream license (`Apache-2.0`, `MIT`, `Gemma Terms of Use`, `Qwen Research License`, `Llama 3.1/3.2 Community License`), surfaced directly in the UI via `LocalLlmModelEntry.license`.

---

## 2. Bundled Resources, Fonts, Icons & Embedded Databases

| Resource | Version / Files | License | Upstream / Owner | Notes |
| :--- | :--- | :--- | :--- | :--- |
| **KaTeX Library** | `0.16.47` | `MIT` | Khan Academy and other contributors (<https://github.com/KaTeX/KaTeX>) | Bundled in frontend JavaScript/CSS for math formula rendering. |
| **KaTeX Fonts** | 60 font files (`KaTeX_AMS`, `KaTeX_Caligraphic`, `KaTeX_Fraktur`, `KaTeX_Main`, `KaTeX_Math`, `KaTeX_SansSerif`, `KaTeX_Script`, `KaTeX_Size1`–`Size4`, `KaTeX_Typewriter` in `.woff2`, `.woff`, `.ttf`) | `OFL-1.1` (SIL Open Font License 1.1) / `MIT` (package wrapper) | KaTeX / MathJax / AMS / Computer Modern contributors (<https://github.com/KaTeX/katex-fonts>) | Bundled unmodified in `dist/assets/`. Subject to SIL OFL-1.1 terms (Reserved Font Names preserved; fonts are not sold standalone; full OFL-1.1 reference below). |
| **Lucide Icons (`lucide-react`)** | `0.511.0` | `ISC` (portions `MIT` via Feather) | Lucide Contributors & Cole Bemis (<https://github.com/lucide-icons/lucide>) | Bundled as tree-shaken React SVG icon components. |
| **SQLite (via `rusqlite` / `libsqlite3-sys`)** | SQLite `3.54.1` (`rusqlite@0.43.0`, `libsqlite3-sys@0.40.0`) | **Public Domain** (SQLite C amalgamation) & `MIT` (Rust bindings) | D. Richard Hipp & SQLite Authors (<https://www.sqlite.org/copyright.html>); The rusqlite developers (<https://github.com/rusqlite/rusqlite>) | Statically compiled via `rusqlite` `bundled` feature. |
| **Echo AI Desktop Icons & Branding** | `src-tauri/icons/{32x32.png, 128x128.png, 128x128@2x.png, icon.png, icon.ico}`, `assets/branding/{logo-mark.svg, logo.svg, banner.svg, social-preview.svg, social-preview.png}` | `MIT` | Echo AI Contributors | Original artwork created for Echo AI; contains no Google, Gemini, Amazon, or third-party logos. |
| **UI Body & Monospace Typography** | System font stacks (`Inter`, OS sans-serif, OS monospace) | OS-Provided | User Operating System | No third-party UI font binaries are bundled and no external font CDNs are loaded (blocked by CSP `font-src 'self' data:`). |

---

## 3. MPL-2.0 Source Code Availability Notice

Echo AI's Rust desktop binary statically links the following **unmodified** third-party crates licensed under the **Mozilla Public License 2.0 (`MPL-2.0`)** as part of a Larger Work pursuant to MPL-2.0 Section 3.3 (pulled in transitively by Tauri):

| Crate | Version | Active Platforms | License | Upstream Source Code |
| :--- | :--- | :--- | :--- | :--- |
| `cssparser` | `0.37.0` | Windows x64, Linux x64 | `MPL-2.0` | https://github.com/servo/rust-cssparser (also on <https://crates.io/crates/cssparser/0.37.0>) |
| `cssparser` | `0.38.0` | Android-only (not compiled on Windows/Linux desktop) | `MPL-2.0` | https://github.com/servo/rust-cssparser (also on <https://crates.io/crates/cssparser/0.38.0>) |
| `cssparser-macros` | `0.7.1` | Windows x64, Linux x64 | `MPL-2.0` | https://github.com/servo/rust-cssparser (also on <https://crates.io/crates/cssparser-macros/0.7.1>) |
| `dtoa-short` | `0.3.5` | Windows x64, Linux x64 | `MPL-2.0` | https://github.com/upsuper/dtoa-short (also on <https://crates.io/crates/dtoa-short/0.3.5>) |
| `option-ext` | `0.2.0` | Windows x64, Linux x64 | `MPL-2.0` | https://github.com/soc/option-ext (also on <https://crates.io/crates/option-ext/0.2.0>) |
| `selectors` | `0.38.0` | Windows x64, Linux x64 | `MPL-2.0` | https://github.com/servo/stylo (also on <https://crates.io/crates/selectors/0.38.0>) |
| `selectors` | `0.41.0` | Android-only (not compiled on Windows/Linux desktop) | `MPL-2.0` | https://github.com/servo/stylo (also on <https://crates.io/crates/selectors/0.41.0>) |

In accordance with MPL-2.0 Section 3.2(a), the complete corresponding source code for each unmodified crate above is publicly available at the upstream repository URLs and crates.io links listed above. Echo AI has not modified any MPL-2.0 source files. If any MPL-2.0 covered file is ever modified in a future distribution, those modified files will be made available under MPL-2.0.

Additionally, the frontend build pipeline uses `lightningcss@1.33.0` (`MPL-2.0`, <https://github.com/parcel-bundler/lightningcss>) strictly as a **development/build-time** CSS compiler via `@tailwindcss/vite`; `lightningcss` is not distributed in Echo AI runtime binaries.

---

## 4. Preserved Upstream Component Notices

### 4.1 KaTeX (`katex@0.16.47`) & KaTeX Fonts

```text
The MIT License (MIT)

Copyright (c) 2013-2020 Khan Academy and other contributors

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

**KaTeX Font Software Notice (`OFL-1.1`):** The KaTeX font files bundled in `dist/assets/KaTeX_*` are distributed under the **SIL Open Font License, Version 1.1** (<https://scripts.sil.org/OFL>, SPDX: `OFL-1.1`). They are bundled unmodified with Echo AI, retain their original Reserved Font Names, and are not sold individually. See <https://github.com/KaTeX/katex-fonts> for upstream font sources and full OFL-1.1 attribution.

### 4.2 Lucide Icons (`lucide-react@0.511.0`)

```text
ISC License

Copyright (c) for portions of Lucide are held by Cole Bemis 2013-2022 as part of Feather (MIT). All other copyright (c) for Lucide are held by Lucide Contributors 2022.

Permission to use, copy, modify, and/or distribute this software for any
purpose with or without fee is hereby granted, provided that the above
copyright notice and this permission notice appear in all copies.

THE SOFTWARE IS PROVIDED "AS IS" AND THE AUTHOR DISCLAIMS ALL WARRANTIES
WITH REGARD TO THIS SOFTWARE INCLUDING ALL IMPLIED WARRANTIES OF
MERCHANTABILITY AND FITNESS. IN NO EVENT SHALL THE AUTHOR BE LIABLE FOR
ANY SPECIAL, DIRECT, INDIRECT, OR CONSEQUENTIAL DAMAGES OR ANY DAMAGES
WHATSOEVER RESULTING FROM LOSS OF USE, DATA OR PROFITS, WHETHER IN AN
ACTION OF CONTRACT, NEGLIGENCE OR OTHER TORTIOUS ACTION, ARISING OUT OF
OR IN CONNECTION WITH THE USE OR PERFORMANCE OF THIS SOFTWARE.
```

### 4.3 Bundled SQLite (`3.54.1`)

```text
2001-09-15
The author disclaims copyright to this source code.  In place of
a legal notice, here is a blessing:
   May you do good and not evil.
   May you find forgiveness for yourself and forgive others.
   May you share freely, never taking more than you give.
```

### 4.4 Cryptography Components (`ring@0.17.14`, `aws-lc-rs@1.19.0`, `aws-lc-sys@0.47.0`)

**`ring@0.17.14`** (`Apache-2.0 AND ISC`, <https://github.com/briansmith/ring>):
```text
*ring* uses an "ISC" license, like BoringSSL used to use, for new code
files. See LICENSE-other-bits for the text of that license.

See LICENSE-BoringSSL for code that was sourced from BoringSSL under the
Apache 2.0 license. Some code that was sourced from BoringSSL under the ISC
license. In each case, the license info is at the top of the file.

See src/polyfill/once_cell/LICENSE-APACHE and src/polyfill/once_cell/LICENSE-MIT
for the license to code that was sourced from the once_cell project.
```

**`aws-lc-rs@1.19.0` & `aws-lc-sys@0.47.0`** (`ISC AND (Apache-2.0 OR ISC) AND Apache-2.0 AND MIT AND BSD-3-Clause AND (Apache-2.0 OR ISC OR MIT) AND (Apache-2.0 OR ISC OR MIT-0)`, <https://github.com/aws/aws-lc-rs>): Permissive cryptographic bindings and AWS-LC / BoringSSL / OpenSSL-derived code licensed under Apache-2.0, ISC, MIT, BSD-3-Clause, and MIT-0.

### 4.5 Unicode Data & ICU4X Components (`Unicode-3.0`)

The following 19 crates (`icu_collections`, `icu_locale_core`, `icu_normalizer`, `icu_normalizer_data`, `icu_properties`, `icu_properties_data`, `icu_provider`, `litemap`, `potential_utf`, `tinystr`, `unicode-ident`, `writeable`, `yoke`, `yoke-derive`, `zerofrom`, `zerofrom-derive`, `zerotrie`, `zerovec`, `zerovec-derive`) include Unicode License v3 notice requirements:

```text
UNICODE LICENSE V3

COPYRIGHT AND PERMISSION NOTICE

Copyright © 2020-2024 Unicode, Inc.

NOTICE TO USER: Carefully read the following legal agreement. BY
DOWNLOADING, INSTALLING, COPYING OR OTHERWISE USING DATA FILES, AND/OR
SOFTWARE, YOU UNEQUIVOCALLY ACCEPT, AND AGREE TO BE BOUND BY, ALL OF THE
TERMS AND CONDITIONS OF THIS AGREEMENT. IF YOU DO NOT AGREE, DO NOT
DOWNLOAD, INSTALL, COPY, DISTRIBUTE OR USE THE DATA FILES OR SOFTWARE.

Permission is hereby granted, free of charge, to any person obtaining a
copy of data files and any associated documentation (the "Data Files") or
software and any associated documentation (the "Software") to deal in the
Data Files or Software without restriction, including without limitation
the rights to use, copy, modify, merge, publish, distribute, and/or sell
copies of the Data Files or Software, and to permit persons to whom the
Data Files or Software are furnished to do so, provided that either (a)
this copyright and permission notice appear with all copies of the Data
Files or Software, or (b) this copyright and permission notice appear in
associated Documentation.

THE DATA FILES AND SOFTWARE ARE PROVIDED "AS IS", WITHOUT WARRANTY OF ANY
KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF
MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT OF
THIRD PARTY RIGHTS.

IN NO EVENT SHALL THE COPYRIGHT HOLDER OR HOLDERS INCLUDED IN THIS NOTICE
BE LIABLE FOR ANY CLAIM, OR ANY SPECIAL INDIRECT OR CONSEQUENTIAL DAMAGES,
OR ANY DAMAGES WHATSOEVER RESULTING FROM LOSS OF USE, DATA OR PROFITS,
WHETHER IN AN ACTION OF CONTRACT, NEGLIGENCE OR OTHER TORTIOUS ACTION,
ARISING OUT OF OR IN CONNECTION WITH THE USE OR PERFORMANCE OF THE DATA
FILES OR SOFTWARE.

Except as contained in this notice, the name of a copyright holder shall
not be used in advertising or otherwise to promote the sale, use or other
dealings in these Data Files or Software without prior written
authorization of the copyright holder.

SPDX-License-Identifier: Unicode-3.0

—

Portions of ICU4X may have been adapted from ICU4C and/or ICU4J.
ICU 1.8.1 to ICU 57.1 © 1995-2016 International Business Machines Corporation and others.
```

### 4.6 `cfg_aliases@0.2.2` Upstream Notice

```text
# 3rd Party Notices

The `cfg_aliases!` macro uses a lot of the code from [`tectonic_cfg_support::target_cfg!`] macro which is under the following license:

[`tectonic_cfg_support::target_cfg!`]: https://github.com/tectonic-typesetting/tectonic/blob/f2439b936470ad27bdf92882064bc4702ee01899/cfg_support/src/lib.rs#L166

    tectonic_cfg_support is licensed under the MIT License.

    Permission is hereby granted, free of charge, to any person obtaining a copy
    of this software and associated documentation files (the “Software”), to deal
    in the Software without restriction, including without limitation the rights
    to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
    copies of the Software, and to permit persons to whom the Software is
    furnished to do so, subject to the following conditions:

    The above copyright notice and this permission notice shall be included in all
    copies or substantial portions of the Software.

    THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
    IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
    FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
    AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
    LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
    OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
    SOFTWARE.
---
```

### 4.7 `uds_windows@1.2.1` Upstream Notice

```text
Third Party Notices

***

rust
Copyright 2016 The Rust Project Developers
Permission is hereby granted, free of charge, to any
person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the
Software without restriction, including without
limitation the rights to use, copy, modify, merge,
publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software
is furnished to do so, subject to the following
conditions:
The above copyright notice and this permission notice
shall be included in all copies or substantial portions
of the Software.
THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF
ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED
TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A
PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT
SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION
OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR
IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.

***

mio
Copyright (c) 2014 Carl Lerche and other MIO contributors
Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:
The above copyright notice and this permission notice shall be included in
all copies or substantial portions of the Software.
THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN
THE SOFTWARE.

***

miow
Copyright (c) 2014 Alex Crichton
Permission is hereby granted, free of charge, to any
person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the
Software without restriction, including without
limitation the rights to use, copy, modify, merge,
publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software
is furnished to do so, subject to the following
conditions:
The above copyright notice and this permission notice
shall be included in all copies or substantial portions
of the Software.
THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF
ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED
TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A
PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT
SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION
OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR
IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.
```

---

## 5. Rust Third-Party Dependencies

Summary from `cargo metadata --format-version 1` & `Cargo.lock`: **677 third-party crate entries** (including `v0.4.0` additions `ash`, `sysinfo`, `ntapi`, `objc2-io-kit`, `objc2-open-directory`). Where crates are multi-licensed with `OR` (e.g., `MIT OR Apache-2.0`, `MIT OR Apache-2.0 OR LGPL-2.1-or-later`), Echo AI elects the **MIT** (or permissive) option.

### 5.1 Direct Rust Dependencies (31 crates)

| Crate | Version | Kind | License (SPDX) | Repository |
| :--- | :--- | :--- | :--- | :--- |
| `ash` | `0.38.0+1.3.281` | direct | `MIT OR Apache-2.0` | https://github.com/ash-rs/ash |
| `async-trait` | `0.1.92` | direct | `MIT OR Apache-2.0` | https://github.com/dtolnay/async-trait |
| `base64` | `0.22.1` | direct | `MIT OR Apache-2.0` | https://github.com/marshallpierce/rust-base64 |
| `futures-util` | `0.3.34` | direct | `MIT OR Apache-2.0` | https://github.com/rust-lang/futures-rs |
| `image` | `0.25.10` | direct | `MIT OR Apache-2.0` | https://github.com/image-rs/image |
| `keyring` | `3.6.3` | direct | `MIT OR Apache-2.0` | https://github.com/hwchen/keyring-rs |
| `quick-xml` | `0.42.0` | direct | `MIT` | https://github.com/tafia/quick-xml |
| `rand` | `0.9.5` | direct | `MIT OR Apache-2.0` | https://github.com/rust-random/rand |
| `reqwest` | `0.13.5` | direct | `MIT OR Apache-2.0` | https://github.com/seanmonstar/reqwest |
| `rusqlite` | `0.43.0` | direct | `MIT` | https://github.com/rusqlite/rusqlite |
| `rustls` | `0.23.46` | direct | `Apache-2.0 OR ISC OR MIT` | https://github.com/rustls/rustls |
| `serde` | `1.0.229` | direct | `MIT OR Apache-2.0` | https://github.com/serde-rs/serde |
| `serde_json` | `1.0.154` | direct | `MIT OR Apache-2.0` | https://github.com/serde-rs/json |
| `sysinfo` | `0.40.4` | direct | `MIT` | https://github.com/GuillaumeGomez/sysinfo |
| `tauri` | `2.12.7` | direct | `Apache-2.0 OR MIT` | https://github.com/tauri-apps/tauri |
| `tauri-build` | `2.7.6` | direct-build | `Apache-2.0 OR MIT` | https://github.com/tauri-apps/tauri |
| `tauri-plugin-global-shortcut` | `2.4.1` | direct | `Apache-2.0 OR MIT` | https://github.com/tauri-apps/plugins-workspace |
| `tauri-plugin-single-instance` | `2.5.5` | direct | `Apache-2.0 OR MIT` | https://github.com/tauri-apps/plugins-workspace |
| `thiserror` | `2.0.21` | direct | `MIT OR Apache-2.0` | https://github.com/dtolnay/thiserror |
| `time` | `0.3.55` | direct | `MIT OR Apache-2.0` | https://github.com/time-rs/time |
| `tokio` | `1.54.1` | direct | `MIT` | https://github.com/tokio-rs/tokio |
| `tokio-tungstenite` | `0.30.0` | direct | `MIT` | https://github.com/snapview/tokio-tungstenite |
| `tokio-util` | `0.7.20` | direct | `MIT` | https://github.com/tokio-rs/tokio |
| `tracing` | `0.1.44` | direct | `MIT` | https://github.com/tokio-rs/tracing |
| `tracing-subscriber` | `0.3.23` | direct | `MIT` | https://github.com/tokio-rs/tracing |
| `url` | `2.5.9` | direct | `MIT OR Apache-2.0` | https://github.com/servo/rust-url |
| `uuid` | `1.29.3` | direct | `Apache-2.0 OR MIT` | https://github.com/uuid-rs/uuid |
| `wasapi` | `0.27.0` | direct | `MIT` | https://github.com/HEnquist/wasapi-rs |
| `windows` | `0.62.2` | direct | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `xcap` | `0.9.10` | direct | `Apache-2.0` | https://github.com/nashaofu/xcap |
| `zip` | `9.9.0` | direct | `MIT OR Apache-2.0` | https://github.com/zip-rs/zip2 |

### 5.2 Complete Rust Third-Party Inventory — Direct & Transitive (677 entries)

<details>
<summary>Expand complete table of all 677 Rust third-party crate entries in Cargo.lock</summary>

| Crate | Version | Scope | License (SPDX) | Repository |
| :--- | :--- | :--- | :--- | :--- |
| `adler2` | `2.0.1` | runtime | `0BSD OR MIT OR Apache-2.0` | https://github.com/oyvindln/adler2 |
| `aes` | `0.8.4` | runtime | `MIT OR Apache-2.0` | https://github.com/RustCrypto/block-ciphers |
| `aho-corasick` | `1.1.5` | runtime | `Unlicense OR MIT` | https://github.com/BurntSushi/aho-corasick |
| `alloc-no-stdlib` | `3.0.0` | runtime | `BSD-3-Clause` | https://github.com/dropbox/rust-alloc-no-stdlib |
| `alloc-stdlib` | `0.3.0` | runtime | `BSD-3-Clause` | https://github.com/dropbox/rust-alloc-no-stdlib |
| `android_system_properties` | `0.1.6` | runtime | `MIT OR Apache-2.0` | https://github.com/nical/android_system_properties |
| `annotate-snippets` | `0.11.5` | build | `MIT OR Apache-2.0` | https://github.com/rust-lang/annotate-snippets-rs |
| `anstyle` | `1.0.14` | build | `MIT OR Apache-2.0` | https://github.com/rust-cli/anstyle |
| `anyhow` | `1.0.105` | runtime | `MIT OR Apache-2.0` | https://github.com/dtolnay/anyhow |
| `arbitrary` | `1.5.0` | runtime | `MIT OR Apache-2.0` | https://github.com/rust-fuzz/arbitrary/ |
| `ash` | `0.38.0+1.3.281` | runtime | `MIT OR Apache-2.0` | https://github.com/ash-rs/ash |
| `ashpd` | `0.14.3` | runtime | `MIT` | https://github.com/bilelmoussaoui/ashpd |
| `async-broadcast` | `0.7.2` | runtime | `MIT OR Apache-2.0` | https://github.com/smol-rs/async-broadcast |
| `async-channel` | `2.5.0` | runtime | `Apache-2.0 OR MIT` | https://github.com/smol-rs/async-channel |
| `async-executor` | `1.14.1` | runtime | `Apache-2.0 OR MIT` | https://github.com/smol-rs/async-executor |
| `async-io` | `2.6.0` | runtime | `Apache-2.0 OR MIT` | https://github.com/smol-rs/async-io |
| `async-lock` | `3.5.0` | runtime | `Apache-2.0 OR MIT` | https://github.com/smol-rs/async-lock |
| `async-process` | `2.5.0` | runtime | `Apache-2.0 OR MIT` | https://github.com/smol-rs/async-process |
| `async-recursion` | `1.2.0` | runtime | `MIT OR Apache-2.0` | https://github.com/dcchut/async-recursion |
| `async-signal` | `0.2.14` | runtime | `Apache-2.0 OR MIT` | https://github.com/smol-rs/async-signal |
| `async-task` | `4.7.1` | runtime | `Apache-2.0 OR MIT` | https://github.com/smol-rs/async-task |
| `async-trait` | `0.1.92` | runtime | `MIT OR Apache-2.0` | https://github.com/dtolnay/async-trait |
| `atk` | `0.18.2` | runtime | `MIT` | https://github.com/gtk-rs/gtk3-rs |
| `atk-sys` | `0.18.2` | runtime | `MIT` | https://github.com/gtk-rs/gtk3-rs |
| `atomic-waker` | `1.1.2` | runtime | `Apache-2.0 OR MIT` | https://github.com/smol-rs/atomic-waker |
| `autocfg` | `1.5.1` | build | `Apache-2.0 OR MIT` | https://github.com/cuviper/autocfg |
| `aws-lc-rs` | `1.19.0` | runtime | `ISC AND (Apache-2.0 OR ISC)` | https://github.com/aws/aws-lc-rs |
| `aws-lc-sys` | `0.47.0` | runtime | `ISC AND (Apache-2.0 OR ISC) AND Apache-2.0 AND MIT AND BSD-3-Clause AND (Apache-2.0 OR ISC OR MIT) AND (Apache-2.0 OR ISC OR MIT-0)` | https://github.com/aws/aws-lc-rs |
| `base64` | `0.21.7` | runtime | `MIT OR Apache-2.0` | https://github.com/marshallpierce/rust-base64 |
| `base64` | `0.22.1` | runtime | `MIT OR Apache-2.0` | https://github.com/marshallpierce/rust-base64 |
| `base64` | `0.23.1` | runtime | `MIT OR Apache-2.0` | https://github.com/marshallpierce/rust-base64 |
| `bindgen` | `0.72.1` | build | `BSD-3-Clause` | https://github.com/rust-lang/rust-bindgen |
| `bit-set` | `0.11.1` | runtime | `Apache-2.0 OR MIT` | https://github.com/contain-rs/bit-vec |
| `bit-set` | `0.8.0` | runtime | `Apache-2.0 OR MIT` | https://github.com/contain-rs/bit-set |
| `bit-vec` | `0.10.2` | runtime | `Apache-2.0 OR MIT` | https://github.com/contain-rs/bit-vec |
| `bit-vec` | `0.8.0` | runtime | `Apache-2.0 OR MIT` | https://github.com/contain-rs/bit-vec |
| `bitflags` | `1.3.2` | runtime | `MIT/Apache-2.0` | https://github.com/bitflags/bitflags |
| `bitflags` | `2.13.2` | runtime | `MIT OR Apache-2.0` | https://github.com/bitflags/bitflags |
| `block-buffer` | `0.10.4` | runtime | `MIT OR Apache-2.0` | https://github.com/RustCrypto/utils |
| `block-buffer` | `0.12.1` | runtime | `MIT OR Apache-2.0` | https://github.com/RustCrypto/utils |
| `block-padding` | `0.3.3` | runtime | `MIT OR Apache-2.0` | https://github.com/RustCrypto/utils |
| `block2` | `0.6.2` | runtime | `MIT` | https://github.com/madsmtm/objc2 |
| `blocking` | `1.7.0` | runtime | `Apache-2.0 OR MIT` | https://github.com/smol-rs/blocking |
| `brotli` | `9.1.3` | runtime | `BSD-3-Clause AND MIT` | https://github.com/dropbox/rust-brotli |
| `brotli-decompressor` | `6.4.0` | runtime | `BSD-3-Clause/MIT` | https://github.com/dropbox/rust-brotli-decompressor |
| `bs58` | `0.5.1` | runtime | `MIT/Apache-2.0` | https://github.com/Nullus157/bs58-rs |
| `bumpalo` | `3.20.4` | runtime | `MIT OR Apache-2.0` | https://github.com/fitzgen/bumpalo |
| `bytemuck` | `1.25.2` | runtime | `Zlib OR Apache-2.0 OR MIT` | https://github.com/Lokathor/bytemuck |
| `bytemuck_derive` | `1.12.1` | runtime | `Zlib OR Apache-2.0 OR MIT` | https://github.com/Lokathor/bytemuck |
| `byteorder` | `1.5.0` | runtime | `Unlicense OR MIT` | https://github.com/BurntSushi/byteorder |
| `byteorder-lite` | `0.1.0` | runtime | `Unlicense OR MIT` | https://github.com/image-rs/byteorder-lite |
| `bytes` | `1.12.2` | runtime | `MIT` | https://github.com/tokio-rs/bytes |
| `cairo-rs` | `0.18.5` | runtime | `MIT` | https://github.com/gtk-rs/gtk-rs-core |
| `cairo-sys-rs` | `0.18.2` | runtime | `MIT` | https://github.com/gtk-rs/gtk-rs-core |
| `camino` | `1.2.6` | runtime | `MIT OR Apache-2.0` | https://github.com/camino-rs/camino |
| `cargo_metadata` | `0.19.2` | runtime | `MIT` | https://github.com/oli-obk/cargo_metadata |
| `cargo_toml` | `1.0.1` | build | `Apache-2.0 OR MIT` | https://gitlab.com/lib.rs/cargo_toml |
| `cargo-platform` | `0.1.9` | runtime | `MIT OR Apache-2.0` | https://github.com/rust-lang/cargo |
| `cbc` | `0.1.2` | runtime | `MIT OR Apache-2.0` | https://github.com/RustCrypto/block-modes |
| `cc` | `1.11.3` | build | `MIT OR Apache-2.0` | https://github.com/rust-lang/cc-rs |
| `cesu8` | `1.1.0` | runtime | `Apache-2.0/MIT` | https://github.com/emk/cesu8-rs |
| `cexpr` | `0.6.0` | build | `Apache-2.0/MIT` | https://github.com/jethrogb/rust-cexpr |
| `cfb` | `0.14.0` | runtime | `MIT` | https://github.com/mdsteele/rust-cfb |
| `cfg_aliases` | `0.2.2` | build | `MIT` | https://github.com/katharostech/cfg_aliases |
| `cfg-expr` | `0.15.8` | build | `MIT OR Apache-2.0` | https://github.com/EmbarkStudios/cfg-expr |
| `cfg-expr` | `0.20.11` | build | `MIT OR Apache-2.0` | https://github.com/EmbarkStudios/cfg-expr |
| `cfg-if` | `1.0.5` | runtime | `MIT OR Apache-2.0` | https://github.com/rust-lang/cfg-if |
| `chacha20` | `0.10.2` | runtime | `MIT OR Apache-2.0` | https://github.com/RustCrypto/stream-ciphers |
| `cipher` | `0.4.4` | runtime | `MIT OR Apache-2.0` | https://github.com/RustCrypto/traits |
| `clang-sys` | `1.9.1` | build | `Apache-2.0` | https://github.com/KyleMayes/clang-sys |
| `cmake` | `0.1.58` | build | `MIT OR Apache-2.0` | https://github.com/rust-lang/cmake-rs |
| `combine` | `4.6.9` | runtime | `MIT` | https://github.com/Marwes/combine |
| `concurrent-queue` | `2.5.0` | runtime | `Apache-2.0 OR MIT` | https://github.com/smol-rs/concurrent-queue |
| `const-oid` | `0.10.3` | runtime | `Apache-2.0 OR MIT` | https://github.com/RustCrypto/formats |
| `constant_time_eq` | `0.6.2` | runtime | `CC0-1.0 OR MIT-0 OR Apache-2.0` | https://codeberg.org/cesarb/constant_time_eq |
| `cookie` | `0.18.3` | runtime | `MIT OR Apache-2.0` | https://github.com/SergioBenitez/cookie-rs |
| `cookie-factory` | `0.3.3` | runtime | `MIT` | https://github.com/rust-bakery/cookie-factory |
| `core_detect` | `1.0.0` | runtime | `MIT/Apache-2.0` | https://github.com/thomcc/core_detect |
| `core-foundation` | `0.10.1` | runtime | `MIT OR Apache-2.0` | https://github.com/servo/core-foundation-rs |
| `core-foundation` | `0.9.4` | runtime | `MIT OR Apache-2.0` | https://github.com/servo/core-foundation-rs |
| `core-foundation-sys` | `0.8.7` | runtime | `MIT OR Apache-2.0` | https://github.com/servo/core-foundation-rs |
| `core-graphics` | `0.25.0` | runtime | `MIT OR Apache-2.0` | https://github.com/servo/core-foundation-rs |
| `core-graphics-types` | `0.2.0` | runtime | `MIT OR Apache-2.0` | https://github.com/servo/core-foundation-rs |
| `cpufeatures` | `0.2.17` | runtime | `MIT OR Apache-2.0` | https://github.com/RustCrypto/utils |
| `cpufeatures` | `0.3.1` | runtime | `MIT OR Apache-2.0` | https://github.com/RustCrypto/utils |
| `crc32fast` | `1.5.6` | runtime | `MIT OR Apache-2.0` | https://github.com/srijs/rust-crc32fast |
| `crossbeam-channel` | `0.5.17` | runtime | `MIT OR Apache-2.0` | https://github.com/crossbeam-rs/crossbeam |
| `crossbeam-utils` | `0.8.23` | runtime | `MIT OR Apache-2.0` | https://github.com/crossbeam-rs/crossbeam |
| `crypto-common` | `0.1.7` | runtime | `MIT OR Apache-2.0` | https://github.com/RustCrypto/traits |
| `crypto-common` | `0.2.2` | runtime | `MIT OR Apache-2.0` | https://github.com/RustCrypto/traits |
| `cssparser` | `0.37.0` | runtime | `MPL-2.0` | https://github.com/servo/rust-cssparser |
| `cssparser` | `0.38.0` | runtime | `MPL-2.0` | https://github.com/servo/rust-cssparser |
| `cssparser-macros` | `0.7.1` | runtime | `MPL-2.0` | https://github.com/servo/rust-cssparser |
| `ctor` | `1.0.14` | runtime | `Apache-2.0 OR MIT` | https://github.com/mmastrac/linktime |
| `darling` | `0.24.1` | runtime | `MIT` | https://github.com/TedDriggs/darling |
| `darling_core` | `0.24.1` | runtime | `MIT` | https://github.com/TedDriggs/darling |
| `darling_macro` | `0.24.1` | runtime | `MIT` | https://github.com/TedDriggs/darling |
| `data-encoding` | `2.11.1` | runtime | `MIT` | https://github.com/ia0/data-encoding |
| `dbus` | `0.9.12` | runtime | `Apache-2.0/MIT` | https://github.com/diwic/dbus-rs |
| `dbus-secret-service` | `4.2.0` | runtime | `MIT OR Apache-2.0` | https://github.com/open-source-cooperative/dbus-secret-service |
| `deranged` | `0.5.9` | runtime | `MIT OR Apache-2.0` | https://github.com/jhpratt/deranged |
| `derive_arbitrary` | `1.5.0` | runtime | `MIT OR Apache-2.0` | https://github.com/rust-fuzz/arbitrary |
| `derive_more` | `2.1.1` | runtime | `MIT` | https://github.com/JelteF/derive_more |
| `derive_more-impl` | `2.1.1` | runtime | `MIT` | https://github.com/JelteF/derive_more |
| `digest` | `0.10.7` | runtime | `MIT OR Apache-2.0` | https://github.com/RustCrypto/traits |
| `digest` | `0.11.3` | runtime | `MIT OR Apache-2.0` | https://github.com/RustCrypto/traits |
| `dirs` | `7.0.0` | runtime | `MIT OR Apache-2.0` | https://codeberg.org/dirs/dirs-rs |
| `dirs-sys` | `0.5.0` | runtime | `MIT OR Apache-2.0` | https://github.com/dirs-dev/dirs-sys-rs |
| `dispatch2` | `0.3.1` | runtime | `Zlib OR Apache-2.0 OR MIT` | https://github.com/madsmtm/objc2 |
| `displaydoc` | `0.2.7` | runtime | `MIT OR Apache-2.0` | https://github.com/yaahc/displaydoc |
| `dlib` | `0.5.3` | runtime | `MIT` | https://github.com/elinorbgr/dlib |
| `dlopen2` | `0.8.2` | runtime | `MIT` | https://github.com/OpenByteDev/dlopen2 |
| `dlopen2_derive` | `0.4.3` | runtime | `MIT` | https://github.com/OpenByteDev/dlopen2 |
| `dom_query` | `0.28.0` | runtime | `MIT` | https://github.com/niklak/dom_query |
| `dom_query` | `0.29.0` | runtime | `MIT` | https://github.com/niklak/dom_query |
| `downcast-rs` | `1.2.1` | runtime | `MIT/Apache-2.0` | https://github.com/marcianx/downcast-rs |
| `dpi` | `0.1.2` | runtime | `Apache-2.0 AND MIT` | https://github.com/rust-windowing/winit |
| `drm` | `0.14.1` | runtime | `MIT` | https://github.com/Smithay/drm-rs |
| `drm` | `0.15.0` | runtime | `MIT` | https://github.com/Smithay/drm-rs |
| `drm-ffi` | `0.9.1` | runtime | `MIT` | https://github.com/Smithay/drm-rs |
| `drm-fourcc` | `2.2.0` | runtime | `MIT` | https://github.com/danielzfranklin/drm-fourcc-rs |
| `drm-sys` | `0.8.1` | runtime | `MIT` | https://github.com/Smithay/drm-rs |
| `dtoa` | `1.0.11` | runtime | `MIT OR Apache-2.0` | https://github.com/dtolnay/dtoa |
| `dtoa-short` | `0.3.5` | runtime | `MPL-2.0` | https://github.com/upsuper/dtoa-short |
| `dunce` | `1.0.5` | runtime | `CC0-1.0 OR MIT-0 OR Apache-2.0` | https://gitlab.com/kornelski/dunce |
| `dyn-clone` | `1.0.20` | runtime | `MIT OR Apache-2.0` | https://github.com/dtolnay/dyn-clone |
| `either` | `1.19.0` | build | `MIT OR Apache-2.0` | https://github.com/rayon-rs/either |
| `embed_plist` | `1.2.2` | runtime | `MIT OR Apache-2.0` | https://github.com/nvzqz/embed-plist-rs |
| `embed-resource` | `3.0.12` | build | `MIT` | https://github.com/nabijaczleweli/rust-embed-resource |
| `encoding_rs` | `0.8.44` | runtime | `(Apache-2.0 OR MIT) AND BSD-3-Clause` | https://github.com/hsivonen/encoding_rs |
| `endi` | `1.1.1` | runtime | `MIT` | https://github.com/zeenix/endi |
| `enumflags2` | `0.7.12` | runtime | `MIT OR Apache-2.0` | https://github.com/meithecatte/enumflags2 |
| `enumflags2_derive` | `0.7.12` | runtime | `MIT OR Apache-2.0` | https://github.com/meithecatte/enumflags2 |
| `equivalent` | `1.0.3` | runtime | `Apache-2.0 OR MIT` | https://github.com/indexmap-rs/equivalent |
| `erased-serde` | `0.4.11` | runtime | `MIT OR Apache-2.0` | https://github.com/dtolnay/erased-serde |
| `errno` | `0.3.15` | runtime | `MIT OR Apache-2.0` | https://github.com/lambda-fairy/rust-errno |
| `event-listener` | `5.4.2` | runtime | `Apache-2.0 OR MIT` | https://github.com/smol-rs/event-listener |
| `event-listener-strategy` | `0.5.4` | runtime | `Apache-2.0 OR MIT` | https://github.com/smol-rs/event-listener-strategy |
| `fallible-iterator` | `0.3.0` | runtime | `MIT/Apache-2.0` | https://github.com/sfackler/rust-fallible-iterator |
| `fallible-streaming-iterator` | `0.1.9` | runtime | `MIT/Apache-2.0` | https://github.com/sfackler/fallible-streaming-iterator |
| `fastrand` | `2.5.0` | runtime | `Apache-2.0 OR MIT` | https://github.com/smol-rs/fastrand |
| `fdeflate` | `0.3.7` | runtime | `MIT OR Apache-2.0` | https://github.com/image-rs/fdeflate |
| `field-offset` | `0.3.6` | runtime | `MIT OR Apache-2.0` | https://github.com/Diggsey/rust-field-offset |
| `find-msvc-tools` | `0.1.15` | build | `MIT OR Apache-2.0` | https://github.com/rust-lang/cc-rs |
| `flate2` | `1.1.11` | runtime | `MIT OR Apache-2.0` | https://github.com/rust-lang/flate2-rs |
| `fnv` | `1.0.7` | runtime | `Apache-2.0 / MIT` | https://github.com/servo/rust-fnv |
| `foldhash` | `0.2.0` | runtime | `Zlib` | https://github.com/orlp/foldhash |
| `foreign-types` | `0.5.0` | runtime | `MIT/Apache-2.0` | https://github.com/sfackler/foreign-types |
| `foreign-types-macros` | `0.2.4` | runtime | `MIT/Apache-2.0` | https://github.com/sfackler/foreign-types |
| `foreign-types-shared` | `0.3.1` | runtime | `MIT/Apache-2.0` | https://github.com/sfackler/foreign-types |
| `form_urlencoded` | `1.2.3` | runtime | `MIT OR Apache-2.0` | https://github.com/servo/rust-url |
| `fs_extra` | `1.3.0` | build | `MIT` | https://github.com/webdesus/fs_extra |
| `futures-channel` | `0.3.34` | runtime | `MIT OR Apache-2.0` | https://github.com/rust-lang/futures-rs |
| `futures-core` | `0.3.34` | runtime | `MIT OR Apache-2.0` | https://github.com/rust-lang/futures-rs |
| `futures-executor` | `0.3.34` | runtime | `MIT OR Apache-2.0` | https://github.com/rust-lang/futures-rs |
| `futures-io` | `0.3.34` | runtime | `MIT OR Apache-2.0` | https://github.com/rust-lang/futures-rs |
| `futures-lite` | `2.6.1` | runtime | `Apache-2.0 OR MIT` | https://github.com/smol-rs/futures-lite |
| `futures-macro` | `0.3.34` | runtime | `MIT OR Apache-2.0` | https://github.com/rust-lang/futures-rs |
| `futures-sink` | `0.3.34` | runtime | `MIT OR Apache-2.0` | https://github.com/rust-lang/futures-rs |
| `futures-task` | `0.3.34` | runtime | `MIT OR Apache-2.0` | https://github.com/rust-lang/futures-rs |
| `futures-util` | `0.3.34` | runtime | `MIT OR Apache-2.0` | https://github.com/rust-lang/futures-rs |
| `gbm` | `0.18.0` | runtime | `MIT` | https://github.com/Smithay/gbm.rs |
| `gbm-sys` | `0.4.0` | runtime | `MIT` | https://github.com/Drakulix/gbm.rs/tree/master/gbm-sys |
| `gdk` | `0.18.2` | runtime | `MIT` | https://github.com/gtk-rs/gtk3-rs |
| `gdk-pixbuf` | `0.18.5` | runtime | `MIT` | https://github.com/gtk-rs/gtk-rs-core |
| `gdk-pixbuf-sys` | `0.18.0` | runtime | `MIT` | https://github.com/gtk-rs/gtk-rs-core |
| `gdk-sys` | `0.18.2` | runtime | `MIT` | https://github.com/gtk-rs/gtk3-rs |
| `gdkwayland-sys` | `0.18.2` | runtime | `MIT` | https://github.com/gtk-rs/gtk3-rs |
| `gdkx11` | `0.18.2` | runtime | `MIT` | https://github.com/gtk-rs/gtk3-rs |
| `gdkx11-sys` | `0.18.2` | runtime | `MIT` | https://github.com/gtk-rs/gtk3-rs |
| `generic-array` | `0.14.7` | runtime | `MIT` | https://github.com/fizyk20/generic-array |
| `gethostname` | `1.1.0` | runtime | `Apache-2.0` | https://codeberg.org/swsnr/gethostname.rs |
| `getrandom` | `0.2.17` | runtime | `MIT OR Apache-2.0` | https://github.com/rust-random/getrandom |
| `getrandom` | `0.3.4` | runtime | `MIT OR Apache-2.0` | https://github.com/rust-random/getrandom |
| `getrandom` | `0.4.3` | runtime | `MIT OR Apache-2.0` | https://github.com/rust-random/getrandom |
| `gio` | `0.18.4` | runtime | `MIT` | https://github.com/gtk-rs/gtk-rs-core |
| `gio-sys` | `0.18.1` | runtime | `MIT` | https://github.com/gtk-rs/gtk-rs-core |
| `gl` | `0.14.0` | runtime | `Apache-2.0` | https://github.com/brendanzab/gl-rs/ |
| `gl_generator` | `0.14.0` | build | `Apache-2.0` | https://github.com/brendanzab/gl-rs/ |
| `glib` | `0.18.5` | runtime | `MIT` | https://github.com/gtk-rs/gtk-rs-core |
| `glib-macros` | `0.18.5` | runtime | `MIT` | https://github.com/gtk-rs/gtk-rs-core |
| `glib-sys` | `0.18.1` | runtime | `MIT` | https://github.com/gtk-rs/gtk-rs-core |
| `glob` | `0.3.4` | runtime | `MIT OR Apache-2.0` | https://github.com/rust-lang/glob |
| `global-hotkey` | `0.8.0` | runtime | `Apache-2.0 OR MIT` | https://github.com/tauri-apps/global-hotkey |
| `gobject-sys` | `0.18.0` | runtime | `MIT` | https://github.com/gtk-rs/gtk-rs-core |
| `gtk` | `0.18.2` | runtime | `MIT` | https://github.com/gtk-rs/gtk3-rs |
| `gtk-sys` | `0.18.2` | runtime | `MIT` | https://github.com/gtk-rs/gtk3-rs |
| `gtk3-macros` | `0.18.2` | runtime | `MIT` | https://github.com/gtk-rs/gtk3-rs |
| `h2` | `0.4.21` | runtime | `MIT` | https://github.com/hyperium/h2 |
| `hashbrown` | `0.12.3` | runtime | `MIT OR Apache-2.0` | https://github.com/rust-lang/hashbrown |
| `hashbrown` | `0.17.2` | runtime | `MIT OR Apache-2.0` | https://github.com/rust-lang/hashbrown |
| `hashlink` | `0.12.2` | runtime | `MIT OR Apache-2.0` | https://github.com/djc/hashlink |
| `heck` | `0.4.1` | runtime | `MIT OR Apache-2.0` | https://github.com/withoutboats/heck |
| `heck` | `0.5.0` | runtime | `MIT OR Apache-2.0` | https://github.com/withoutboats/heck |
| `hermit-abi` | `0.5.3` | runtime | `MIT OR Apache-2.0` | https://github.com/hermit-os/hermit-rs |
| `hex` | `0.4.3` | runtime | `MIT OR Apache-2.0` | https://github.com/KokaKiwi/rust-hex |
| `hkdf` | `0.12.4` | runtime | `MIT OR Apache-2.0` | https://github.com/RustCrypto/KDFs/ |
| `hmac` | `0.12.1` | runtime | `MIT OR Apache-2.0` | https://github.com/RustCrypto/MACs |
| `html5ever` | `0.39.0` | runtime | `MIT OR Apache-2.0` | https://github.com/servo/html5ever |
| `html5ever` | `0.40.1` | runtime | `MIT OR Apache-2.0` | https://github.com/servo/html5ever |
| `http` | `1.5.0` | runtime | `MIT OR Apache-2.0` | https://github.com/hyperium/http |
| `http-body` | `1.1.0` | runtime | `MIT` | https://github.com/hyperium/http-body |
| `http-body-util` | `0.1.5` | runtime | `MIT` | https://github.com/hyperium/http-body |
| `httparse` | `1.10.1` | runtime | `MIT OR Apache-2.0` | https://github.com/seanmonstar/httparse |
| `hybrid-array` | `0.4.15` | runtime | `MIT OR Apache-2.0` | https://github.com/RustCrypto/hybrid-array |
| `hyper` | `1.13.0` | runtime | `MIT` | https://github.com/hyperium/hyper |
| `hyper-rustls` | `0.27.10` | runtime | `Apache-2.0 OR ISC OR MIT` | https://github.com/rustls/hyper-rustls |
| `hyper-util` | `0.1.21` | runtime | `MIT` | https://github.com/hyperium/hyper-util |
| `iana-time-zone` | `0.1.65` | runtime | `MIT OR Apache-2.0` | https://github.com/strawlab/iana-time-zone |
| `iana-time-zone-haiku` | `0.1.2` | runtime | `MIT OR Apache-2.0` | https://github.com/strawlab/iana-time-zone |
| `ico` | `0.6.0` | runtime | `MIT` | https://github.com/mdsteele/rust-ico |
| `icu_collections` | `2.4.0` | runtime | `Unicode-3.0` | https://github.com/unicode-org/icu4x |
| `icu_locale_core` | `2.4.0` | runtime | `Unicode-3.0` | https://github.com/unicode-org/icu4x |
| `icu_normalizer` | `2.4.0` | runtime | `Unicode-3.0` | https://github.com/unicode-org/icu4x |
| `icu_normalizer_data` | `2.4.0` | runtime | `Unicode-3.0` | https://github.com/unicode-org/icu4x |
| `icu_properties` | `2.4.0` | runtime | `Unicode-3.0` | https://github.com/unicode-org/icu4x |
| `icu_properties_data` | `2.4.0` | runtime | `Unicode-3.0` | https://github.com/unicode-org/icu4x |
| `icu_provider` | `2.4.0` | runtime | `Unicode-3.0` | https://github.com/unicode-org/icu4x |
| `ident_case` | `1.0.1` | runtime | `MIT/Apache-2.0` | https://github.com/TedDriggs/ident_case |
| `idna` | `1.1.0` | runtime | `MIT OR Apache-2.0` | https://github.com/servo/rust-url/ |
| `idna_adapter` | `1.2.2` | runtime | `Apache-2.0 OR MIT` | https://github.com/hsivonen/idna_adapter |
| `image` | `0.25.10` | runtime | `MIT OR Apache-2.0` | https://github.com/image-rs/image |
| `indexmap` | `1.9.3` | runtime | `Apache-2.0 OR MIT` | https://github.com/bluss/indexmap |
| `indexmap` | `2.14.2` | runtime | `Apache-2.0 OR MIT` | https://github.com/indexmap-rs/indexmap |
| `infer` | `0.22.0` | runtime | `MIT` | https://github.com/bojand/infer |
| `inout` | `0.1.4` | runtime | `MIT OR Apache-2.0` | https://github.com/RustCrypto/utils |
| `ipnet` | `2.12.2` | runtime | `MIT OR Apache-2.0` | https://github.com/krisprice/ipnet |
| `itertools` | `0.13.0` | build | `MIT OR Apache-2.0` | https://github.com/rust-itertools/itertools |
| `itoa` | `1.0.19` | runtime | `MIT OR Apache-2.0` | https://github.com/dtolnay/itoa |
| `javascriptcore-rs` | `1.1.2` | runtime | `MIT` | https://github.com/tauri-apps/javascriptcore-rs |
| `javascriptcore-rs-sys` | `1.1.1` | runtime | `MIT` | https://github.com/tauri-apps/javascriptcore-rs |
| `jiff` | `0.2.46` | runtime | `Unlicense OR MIT` | https://github.com/BurntSushi/jiff |
| `jiff` | `1.0.3` | runtime | `Unlicense OR MIT` | https://github.com/BurntSushi/jiff |
| `jiff-core` | `0.1.8` | runtime | `Unlicense OR MIT` | https://github.com/BurntSushi/jiff |
| `jiff-core` | `1.0.2` | runtime | `Unlicense OR MIT` | https://github.com/BurntSushi/jiff |
| `jiff-static` | `0.2.46` | runtime | `Unlicense OR MIT` | https://github.com/BurntSushi/jiff |
| `jiff-static` | `1.0.3` | runtime | `Unlicense OR MIT` | https://github.com/BurntSushi/jiff |
| `jiff-tzdb` | `0.1.10` | runtime | `Unlicense OR MIT` | https://github.com/BurntSushi/jiff |
| `jiff-tzdb` | `1.0.0` | runtime | `Unlicense OR MIT` | https://github.com/BurntSushi/jiff |
| `jiff-tzdb-platform` | `0.1.3` | runtime | `Unlicense OR MIT` | https://github.com/BurntSushi/jiff |
| `jiff-tzdb-platform` | `1.0.0` | runtime | `Unlicense OR MIT` | https://github.com/BurntSushi/jiff |
| `jni` | `0.21.1` | runtime | `MIT/Apache-2.0` | https://github.com/jni-rs/jni-rs |
| `jni` | `0.22.4` | runtime | `MIT OR Apache-2.0` | https://github.com/jni-rs/jni-rs |
| `jni-macros` | `0.22.4` | runtime | `MIT OR Apache-2.0` | https://github.com/jni-rs/jni-rs |
| `jni-sys` | `0.3.1` | runtime | `MIT OR Apache-2.0` | https://github.com/jni-rs/jni-sys |
| `jni-sys` | `0.4.1` | runtime | `MIT OR Apache-2.0` | https://github.com/jni-rs/jni-sys |
| `jni-sys-macros` | `0.4.1` | runtime | `MIT OR Apache-2.0` | https://github.com/jni-rs/jni-sys |
| `jobserver` | `0.1.35` | build | `MIT OR Apache-2.0` | https://github.com/rust-lang/jobserver-rs |
| `js-sys` | `0.3.107` | runtime | `MIT OR Apache-2.0` | https://github.com/wasm-bindgen/wasm-bindgen/tree/master/crates/js-sys |
| `json-patch` | `4.2.0` | runtime | `MIT/Apache-2.0` | https://github.com/idubrov/json-patch |
| `jsonptr` | `0.7.1` | runtime | `MIT OR Apache-2.0` | https://github.com/chanced/jsonptr |
| `keyboard-types` | `0.7.0` | runtime | `MIT OR Apache-2.0` | https://github.com/pyfisch/keyboard-types |
| `keyboard-types` | `0.8.3` | runtime | `MIT OR Apache-2.0` | https://github.com/rust-windowing/keyboard-types |
| `keyring` | `3.6.3` | runtime | `MIT OR Apache-2.0` | https://github.com/hwchen/keyring-rs |
| `khronos_api` | `3.1.0` | build | `Apache-2.0` | https://github.com/brendanzab/gl-rs/ |
| `khronos-egl` | `6.0.0` | runtime | `MIT/Apache-2.0` | https://github.com/timothee-haudebourg/khronos-egl |
| `lazy_static` | `1.5.1` | runtime | `MIT OR Apache-2.0` | https://github.com/rust-lang-nursery/lazy-static.rs |
| `libappindicator` | `0.9.0` | runtime | `Apache-2.0 OR MIT` | — |
| `libappindicator-sys` | `0.9.0` | runtime | `Apache-2.0 OR MIT` | — |
| `libc` | `0.2.191` | runtime | `MIT OR Apache-2.0` | https://github.com/rust-lang/libc |
| `libdbus-sys` | `0.2.7` | runtime | `Apache-2.0/MIT` | https://github.com/diwic/dbus-rs |
| `libloading` | `0.7.4` | runtime | `ISC` | https://github.com/nagisa/rust_libloading/ |
| `libloading` | `0.8.9` | runtime | `ISC` | https://github.com/nagisa/rust_libloading/ |
| `libredox` | `0.1.25` | runtime | `MIT` | https://gitlab.redox-os.org/redox-os/libredox |
| `libspa` | `0.10.1` | runtime | `MIT` | https://gitlab.freedesktop.org/pipewire/pipewire-rs |
| `libspa-sys` | `0.10.1` | runtime | `MIT` | https://gitlab.freedesktop.org/pipewire/pipewire-rs |
| `libsqlite3-sys` | `0.40.0` | runtime | `MIT` | https://github.com/rusqlite/rusqlite |
| `libwayshot-xcap` | `0.3.3` | runtime | `BSD-2-Clause` | https://github.com/nashaofu/wayshot |
| `link-section` | `0.19.4` | runtime | `Apache-2.0 OR MIT` | https://github.com/mmastrac/linktime |
| `linux-raw-sys` | `0.12.1` | runtime | `Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT` | https://github.com/sunfishcode/linux-raw-sys |
| `linux-raw-sys` | `0.4.15` | runtime | `Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT` | https://github.com/sunfishcode/linux-raw-sys |
| `linux-raw-sys` | `0.9.4` | runtime | `Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT` | https://github.com/sunfishcode/linux-raw-sys |
| `litemap` | `0.8.3` | runtime | `Unicode-3.0` | https://github.com/unicode-org/icu4x |
| `lock_api` | `0.4.14` | runtime | `MIT OR Apache-2.0` | https://github.com/Amanieu/parking_lot |
| `log` | `0.4.35` | runtime | `MIT OR Apache-2.0` | https://github.com/rust-lang/log |
| `markup5ever` | `0.39.0` | runtime | `MIT OR Apache-2.0` | https://github.com/servo/html5ever |
| `markup5ever` | `0.40.0` | runtime | `MIT OR Apache-2.0` | https://github.com/servo/html5ever |
| `matchers` | `0.2.0` | runtime | `MIT` | https://github.com/hawkw/matchers |
| `memchr` | `2.8.3` | runtime | `Unlicense OR MIT` | https://github.com/BurntSushi/memchr |
| `memmap2` | `0.9.12` | runtime | `MIT OR Apache-2.0` | https://github.com/RazrFalcon/memmap2-rs |
| `memoffset` | `0.9.1` | runtime | `MIT` | https://github.com/Gilnaa/memoffset |
| `mime` | `0.3.18` | runtime | `MIT OR Apache-2.0` | https://github.com/hyperium/mime |
| `minimal-lexical` | `0.2.1` | build | `MIT/Apache-2.0` | https://github.com/Alexhuszagh/minimal-lexical |
| `miniz_oxide` | `0.8.9` | runtime | `MIT OR Zlib OR Apache-2.0` | https://github.com/Frommi/miniz_oxide/tree/master/miniz_oxide |
| `miniz_oxide` | `0.9.1` | runtime | `MIT OR Zlib OR Apache-2.0` | https://github.com/Frommi/miniz_oxide/tree/master/miniz_oxide |
| `mio` | `1.2.5` | runtime | `MIT` | https://github.com/tokio-rs/mio |
| `moxcms` | `0.8.1` | runtime | `BSD-3-Clause OR Apache-2.0` | https://github.com/awxkee/moxcms |
| `muda` | `0.20.0` | runtime | `Apache-2.0 OR MIT` | https://github.com/tauri-apps/muda |
| `multiversion_no_op` | `1.0.0` | runtime | `Apache-2.0 OR MIT` | https://github.com/hsivonen/multiversion_no_op |
| `ndk` | `0.9.0` | runtime | `MIT OR Apache-2.0` | https://github.com/rust-mobile/ndk |
| `ndk-context` | `0.1.1` | runtime | `MIT OR Apache-2.0` | https://github.com/rust-windowing/android-ndk-rs |
| `ndk-sys` | `0.6.0+11769913` | runtime | `MIT OR Apache-2.0` | https://github.com/rust-mobile/ndk |
| `new_debug_unreachable` | `1.0.6` | runtime | `MIT` | https://github.com/mbrubeck/rust-debug-unreachable |
| `nix` | `0.29.0` | runtime | `MIT` | https://github.com/nix-rust/nix |
| `nix` | `0.32.0` | runtime | `MIT` | https://github.com/nix-rust/nix |
| `nom` | `7.1.3` | build | `MIT` | https://github.com/Geal/nom |
| `nom` | `8.0.0` | runtime | `MIT` | https://github.com/rust-bakery/nom |
| `ntapi` | `0.4.3` | runtime | `Apache-2.0 OR MIT` | https://github.com/MSxDOS/ntapi |
| `nu-ansi-term` | `0.50.3` | runtime | `MIT` | https://github.com/nushell/nu-ansi-term |
| `num` | `0.4.3` | runtime | `MIT OR Apache-2.0` | https://github.com/rust-num/num |
| `num_enum` | `0.7.6` | runtime | `BSD-3-Clause OR MIT OR Apache-2.0` | https://github.com/illicitonion/num_enum |
| `num_enum_derive` | `0.7.6` | runtime | `BSD-3-Clause OR MIT OR Apache-2.0` | https://github.com/illicitonion/num_enum |
| `num-bigint` | `0.4.8` | runtime | `MIT OR Apache-2.0` | https://github.com/rust-num/num-bigint |
| `num-complex` | `0.4.6` | runtime | `MIT OR Apache-2.0` | https://github.com/rust-num/num-complex |
| `num-conv` | `0.2.2` | runtime | `MIT OR Apache-2.0` | https://github.com/jhpratt/num-conv |
| `num-integer` | `0.1.47` | runtime | `MIT OR Apache-2.0` | https://github.com/rust-num/num-integer |
| `num-iter` | `0.1.46` | runtime | `MIT OR Apache-2.0` | https://github.com/rust-num/num-iter |
| `num-rational` | `0.4.2` | runtime | `MIT OR Apache-2.0` | https://github.com/rust-num/num-rational |
| `num-traits` | `0.2.19` | runtime | `MIT OR Apache-2.0` | https://github.com/rust-num/num-traits |
| `objc2` | `0.6.5` | runtime | `MIT` | https://github.com/madsmtm/objc2 |
| `objc2-app-kit` | `0.3.2` | runtime | `Zlib OR Apache-2.0 OR MIT` | https://github.com/madsmtm/objc2 |
| `objc2-av-foundation` | `0.3.2` | runtime | `Zlib OR Apache-2.0 OR MIT` | https://github.com/madsmtm/objc2 |
| `objc2-cloud-kit` | `0.3.2` | runtime | `Zlib OR Apache-2.0 OR MIT` | https://github.com/madsmtm/objc2 |
| `objc2-core-audio` | `0.3.2` | runtime | `Zlib OR Apache-2.0 OR MIT` | https://github.com/madsmtm/objc2 |
| `objc2-core-audio-types` | `0.3.2` | runtime | `Zlib OR Apache-2.0 OR MIT` | https://github.com/madsmtm/objc2 |
| `objc2-core-data` | `0.3.2` | runtime | `Zlib OR Apache-2.0 OR MIT` | https://github.com/madsmtm/objc2 |
| `objc2-core-foundation` | `0.3.2` | runtime | `Zlib OR Apache-2.0 OR MIT` | https://github.com/madsmtm/objc2 |
| `objc2-core-graphics` | `0.3.2` | runtime | `Zlib OR Apache-2.0 OR MIT` | https://github.com/madsmtm/objc2 |
| `objc2-core-image` | `0.3.2` | runtime | `Zlib OR Apache-2.0 OR MIT` | https://github.com/madsmtm/objc2 |
| `objc2-core-location` | `0.3.2` | runtime | `Zlib OR Apache-2.0 OR MIT` | https://github.com/madsmtm/objc2 |
| `objc2-core-media` | `0.3.2` | runtime | `Zlib OR Apache-2.0 OR MIT` | https://github.com/madsmtm/objc2 |
| `objc2-core-text` | `0.3.2` | runtime | `Zlib OR Apache-2.0 OR MIT` | https://github.com/madsmtm/objc2 |
| `objc2-core-video` | `0.3.2` | runtime | `Zlib OR Apache-2.0 OR MIT` | https://github.com/madsmtm/objc2 |
| `objc2-encode` | `4.1.0` | runtime | `MIT` | https://github.com/madsmtm/objc2 |
| `objc2-exception-helper` | `0.1.1` | runtime | `Zlib OR Apache-2.0 OR MIT` | https://github.com/madsmtm/objc2 |
| `objc2-foundation` | `0.3.2` | runtime | `MIT` | https://github.com/madsmtm/objc2 |
| `objc2-io-kit` | `0.3.2` | runtime | `Zlib OR Apache-2.0 OR MIT` | https://github.com/madsmtm/objc2 |
| `objc2-io-surface` | `0.3.2` | runtime | `Zlib OR Apache-2.0 OR MIT` | https://github.com/madsmtm/objc2 |
| `objc2-open-directory` | `0.3.2` | runtime | `Zlib OR Apache-2.0 OR MIT` | https://github.com/madsmtm/objc2 |
| `objc2-quartz-core` | `0.3.2` | runtime | `Zlib OR Apache-2.0 OR MIT` | https://github.com/madsmtm/objc2 |
| `objc2-ui-kit` | `0.3.2` | runtime | `Zlib OR Apache-2.0 OR MIT` | https://github.com/madsmtm/objc2 |
| `objc2-user-notifications` | `0.3.2` | runtime | `Zlib OR Apache-2.0 OR MIT` | https://github.com/madsmtm/objc2 |
| `objc2-web-kit` | `0.3.2` | runtime | `Zlib OR Apache-2.0 OR MIT` | https://github.com/madsmtm/objc2 |
| `once_cell` | `1.21.4` | runtime | `MIT OR Apache-2.0` | https://github.com/matklad/once_cell |
| `openssl-probe` | `0.2.2` | runtime | `MIT OR Apache-2.0` | https://github.com/rustls/openssl-probe |
| `option-ext` | `0.2.0` | runtime | `MPL-2.0` | https://github.com/soc/option-ext |
| `ordered-stream` | `0.2.0` | runtime | `MIT OR Apache-2.0` | https://github.com/danieldg/ordered-stream |
| `pango` | `0.18.3` | runtime | `MIT` | https://github.com/gtk-rs/gtk-rs-core |
| `pango-sys` | `0.18.0` | runtime | `MIT` | https://github.com/gtk-rs/gtk-rs-core |
| `parking` | `2.2.1` | runtime | `Apache-2.0 OR MIT` | https://github.com/smol-rs/parking |
| `parking_lot` | `0.12.5` | runtime | `MIT OR Apache-2.0` | https://github.com/Amanieu/parking_lot |
| `parking_lot_core` | `0.9.12` | runtime | `MIT OR Apache-2.0` | https://github.com/Amanieu/parking_lot |
| `percent-encoding` | `2.3.2` | runtime | `MIT OR Apache-2.0` | https://github.com/servo/rust-url/ |
| `phf` | `0.13.1` | runtime | `MIT` | https://github.com/rust-phf/rust-phf |
| `phf` | `0.14.0` | runtime | `MIT` | https://github.com/rust-phf/rust-phf |
| `phf_codegen` | `0.13.1` | build | `MIT` | https://github.com/rust-phf/rust-phf |
| `phf_codegen` | `0.14.0` | build | `MIT` | https://github.com/rust-phf/rust-phf |
| `phf_generator` | `0.13.1` | runtime | `MIT` | https://github.com/rust-phf/rust-phf |
| `phf_generator` | `0.14.0` | runtime | `MIT` | https://github.com/rust-phf/rust-phf |
| `phf_macros` | `0.13.1` | runtime | `MIT` | https://github.com/rust-phf/rust-phf |
| `phf_macros` | `0.14.0` | runtime | `MIT` | https://github.com/rust-phf/rust-phf |
| `phf_shared` | `0.13.1` | runtime | `MIT` | https://github.com/rust-phf/rust-phf |
| `phf_shared` | `0.14.0` | runtime | `MIT` | https://github.com/rust-phf/rust-phf |
| `pin-project-lite` | `0.2.18` | runtime | `Apache-2.0 OR MIT` | https://github.com/taiki-e/pin-project-lite |
| `piper` | `0.2.5` | runtime | `MIT OR Apache-2.0` | https://github.com/smol-rs/piper |
| `pipewire` | `0.10.1` | runtime | `MIT` | https://gitlab.freedesktop.org/pipewire/pipewire-rs |
| `pipewire-sys` | `0.10.1` | runtime | `MIT` | https://gitlab.freedesktop.org/pipewire/pipewire-rs |
| `pkg-config` | `0.3.34` | build | `MIT OR Apache-2.0` | https://github.com/rust-lang/pkg-config-rs |
| `plist` | `1.10.4` | runtime | `MIT` | https://github.com/ebarnard/rust-plist/ |
| `png` | `0.18.1` | runtime | `MIT OR Apache-2.0` | https://github.com/image-rs/image-png |
| `polling` | `3.11.0` | runtime | `Apache-2.0 OR MIT` | https://github.com/smol-rs/polling |
| `pollster` | `1.0.3` | runtime | `MIT OR Apache-2.0` | https://github.com/zesterer/pollster |
| `portable-atomic` | `1.15.0` | runtime | `Apache-2.0 OR MIT` | https://github.com/taiki-e/portable-atomic |
| `portable-atomic-util` | `0.2.8` | runtime | `Apache-2.0 OR MIT` | https://github.com/taiki-e/portable-atomic-util |
| `potential_utf` | `0.1.6` | runtime | `Unicode-3.0` | https://github.com/unicode-org/icu4x |
| `powerfmt` | `0.2.1` | runtime | `MIT OR Apache-2.0` | https://github.com/jhpratt/powerfmt |
| `ppv-lite86` | `0.2.21` | runtime | `MIT OR Apache-2.0` | https://github.com/cryptocorrosion/cryptocorrosion |
| `precomputed-hash` | `0.1.1` | runtime | `MIT` | https://github.com/emilio/precomputed-hash |
| `proc-macro-crate` | `1.3.1` | runtime | `MIT OR Apache-2.0` | https://github.com/bkchr/proc-macro-crate |
| `proc-macro-crate` | `2.0.2` | runtime | `MIT OR Apache-2.0` | https://github.com/bkchr/proc-macro-crate |
| `proc-macro-crate` | `3.5.0` | runtime | `MIT OR Apache-2.0` | https://github.com/bkchr/proc-macro-crate |
| `proc-macro-error` | `1.0.4` | runtime | `MIT OR Apache-2.0` | https://gitlab.com/CreepySkeleton/proc-macro-error |
| `proc-macro-error-attr` | `1.0.4` | runtime | `MIT OR Apache-2.0` | https://gitlab.com/CreepySkeleton/proc-macro-error |
| `proc-macro2` | `1.0.107` | runtime | `MIT OR Apache-2.0` | https://github.com/dtolnay/proc-macro2 |
| `pxfm` | `0.1.30` | runtime | `BSD-3-Clause OR Apache-2.0` | https://github.com/awxkee/pxfm |
| `quick-xml` | `0.41.0` | runtime | `MIT` | https://github.com/tafia/quick-xml |
| `quick-xml` | `0.42.0` | runtime | `MIT` | https://github.com/tafia/quick-xml |
| `quote` | `1.0.47` | runtime | `MIT OR Apache-2.0` | https://github.com/dtolnay/quote |
| `r-efi` | `5.3.0` | runtime | `MIT OR Apache-2.0 OR LGPL-2.1-or-later` | https://github.com/r-efi/r-efi |
| `r-efi` | `6.0.0` | runtime | `MIT OR Apache-2.0 OR LGPL-2.1-or-later` | https://github.com/r-efi/r-efi |
| `rand` | `0.10.4` | runtime | `MIT OR Apache-2.0` | https://github.com/rust-random/rand |
| `rand` | `0.8.8` | runtime | `MIT OR Apache-2.0` | https://github.com/rust-random/rand |
| `rand` | `0.9.5` | runtime | `MIT OR Apache-2.0` | https://github.com/rust-random/rand |
| `rand_chacha` | `0.3.1` | runtime | `MIT OR Apache-2.0` | https://github.com/rust-random/rand |
| `rand_chacha` | `0.9.0` | runtime | `MIT OR Apache-2.0` | https://github.com/rust-random/rand |
| `rand_core` | `0.10.1` | runtime | `MIT OR Apache-2.0` | https://github.com/rust-random/rand_core |
| `rand_core` | `0.6.4` | runtime | `MIT OR Apache-2.0` | https://github.com/rust-random/rand |
| `rand_core` | `0.9.5` | runtime | `MIT OR Apache-2.0` | https://github.com/rust-random/rand |
| `raw-window-handle` | `0.6.2` | runtime | `MIT OR Apache-2.0 OR Zlib` | https://github.com/rust-windowing/raw-window-handle |
| `redox_syscall` | `0.5.18` | runtime | `MIT` | https://gitlab.redox-os.org/redox-os/syscall |
| `redox_users` | `0.5.3` | runtime | `MIT` | https://gitlab.redox-os.org/redox-os/users |
| `ref-cast` | `1.0.27` | runtime | `MIT OR Apache-2.0` | https://github.com/dtolnay/ref-cast |
| `ref-cast-impl` | `1.0.27` | runtime | `MIT OR Apache-2.0` | https://github.com/dtolnay/ref-cast |
| `regex` | `1.13.2` | runtime | `MIT OR Apache-2.0` | https://github.com/rust-lang/regex |
| `regex-automata` | `0.4.19` | runtime | `MIT OR Apache-2.0` | https://github.com/rust-lang/regex |
| `regex-syntax` | `0.8.12` | runtime | `MIT OR Apache-2.0` | https://github.com/rust-lang/regex |
| `reqwest` | `0.13.5` | runtime | `MIT OR Apache-2.0` | https://github.com/seanmonstar/reqwest |
| `ring` | `0.17.14` | runtime | `Apache-2.0 AND ISC` | https://github.com/briansmith/ring |
| `rsqlite-vfs` | `0.2.0` | runtime | `MIT` | https://github.com/Spxg/sqlite-wasm-rs |
| `rusqlite` | `0.43.0` | runtime | `MIT` | https://github.com/rusqlite/rusqlite |
| `rustc_version` | `0.4.1` | build | `MIT OR Apache-2.0` | https://github.com/djc/rustc-version-rs |
| `rustc-hash` | `2.1.3` | runtime | `Apache-2.0 OR MIT` | https://github.com/rust-lang/rustc-hash |
| `rustix` | `0.38.44` | runtime | `Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT` | https://github.com/bytecodealliance/rustix |
| `rustix` | `1.1.6` | runtime | `Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT` | https://github.com/bytecodealliance/rustix |
| `rustls` | `0.23.46` | runtime | `Apache-2.0 OR ISC OR MIT` | https://github.com/rustls/rustls |
| `rustls-native-certs` | `0.8.5` | runtime | `Apache-2.0 OR ISC OR MIT` | https://github.com/rustls/rustls-native-certs |
| `rustls-pki-types` | `1.16.0` | runtime | `MIT OR Apache-2.0` | https://github.com/rustls/pki-types |
| `rustls-platform-verifier` | `0.7.1` | runtime | `MIT OR Apache-2.0` | https://github.com/rustls/rustls-platform-verifier |
| `rustls-platform-verifier-android` | `0.2.0` | runtime | `MIT OR Apache-2.0` | https://github.com/rustls/rustls-platform-verifier |
| `rustls-webpki` | `0.103.17` | runtime | `ISC` | https://github.com/rustls/webpki |
| `rustversion` | `1.0.23` | runtime | `MIT OR Apache-2.0` | https://github.com/dtolnay/rustversion |
| `same-file` | `1.0.6` | runtime | `Unlicense/MIT` | https://github.com/BurntSushi/same-file |
| `schannel` | `0.1.30` | runtime | `MIT` | https://github.com/steffengy/schannel-rs |
| `schemars` | `0.8.22` | runtime | `MIT` | https://github.com/GREsau/schemars |
| `schemars` | `0.9.0` | runtime | `MIT` | https://github.com/GREsau/schemars |
| `schemars` | `1.2.3` | runtime | `MIT` | https://github.com/GREsau/schemars |
| `schemars_derive` | `0.8.22` | runtime | `MIT` | https://github.com/GREsau/schemars |
| `scoped-tls` | `1.0.1` | runtime | `MIT/Apache-2.0` | https://github.com/alexcrichton/scoped-tls |
| `scopeguard` | `1.2.0` | runtime | `MIT OR Apache-2.0` | https://github.com/bluss/scopeguard |
| `secret-service` | `4.0.0` | runtime | `MIT OR Apache-2.0` | https://github.com/hwchen/secret-service-rs |
| `security-framework` | `3.7.0` | runtime | `MIT OR Apache-2.0` | https://github.com/kornelski/rust-security-framework |
| `security-framework-sys` | `2.17.0` | runtime | `MIT OR Apache-2.0` | https://github.com/kornelski/rust-security-framework |
| `selectors` | `0.38.0` | runtime | `MPL-2.0` | https://github.com/servo/stylo |
| `selectors` | `0.41.0` | runtime | `MPL-2.0` | https://github.com/servo/stylo |
| `semver` | `1.0.28` | runtime | `MIT OR Apache-2.0` | https://github.com/dtolnay/semver |
| `serde` | `1.0.229` | runtime | `MIT OR Apache-2.0` | https://github.com/serde-rs/serde |
| `serde_core` | `1.0.229` | runtime | `MIT OR Apache-2.0` | https://github.com/serde-rs/serde |
| `serde_derive` | `1.0.229` | runtime | `MIT OR Apache-2.0` | https://github.com/serde-rs/serde |
| `serde_derive_internals` | `0.29.1` | runtime | `MIT OR Apache-2.0` | https://github.com/serde-rs/serde |
| `serde_json` | `1.0.154` | runtime | `MIT OR Apache-2.0` | https://github.com/serde-rs/json |
| `serde_repr` | `0.1.21` | runtime | `MIT OR Apache-2.0` | https://github.com/dtolnay/serde-repr |
| `serde_spanned` | `0.6.9` | runtime | `MIT OR Apache-2.0` | https://github.com/toml-rs/toml |
| `serde_spanned` | `1.1.3` | runtime | `MIT OR Apache-2.0` | https://github.com/toml-rs/toml |
| `serde_with` | `3.25.0` | runtime | `MIT OR Apache-2.0` | https://github.com/jonasbb/serde_with/ |
| `serde_with_macros` | `3.25.0` | runtime | `MIT OR Apache-2.0` | https://github.com/jonasbb/serde_with/ |
| `serde-untagged` | `0.1.9` | runtime | `MIT OR Apache-2.0` | https://github.com/dtolnay/serde-untagged |
| `serialize-to-javascript` | `0.1.2` | runtime | `MIT OR Apache-2.0` | https://github.com/chippers/serialize-to-javascript |
| `serialize-to-javascript-impl` | `0.1.2` | runtime | `MIT OR Apache-2.0` | https://github.com/chippers/serialize-to-javascript |
| `servo_arc` | `0.4.3` | runtime | `MIT OR Apache-2.0` | https://github.com/servo/stylo |
| `servo_arc` | `0.5.0` | runtime | `MIT OR Apache-2.0` | https://github.com/servo/stylo |
| `sha1` | `0.10.7` | runtime | `MIT OR Apache-2.0` | https://github.com/RustCrypto/hashes |
| `sha1` | `0.11.0` | runtime | `MIT OR Apache-2.0` | https://github.com/RustCrypto/hashes |
| `sha2` | `0.10.9` | runtime | `MIT OR Apache-2.0` | https://github.com/RustCrypto/hashes |
| `sha2` | `0.11.1` | runtime | `MIT OR Apache-2.0` | https://github.com/RustCrypto/hashes |
| `sharded-slab` | `0.1.7` | runtime | `MIT` | https://github.com/hawkw/sharded-slab |
| `shlex` | `1.3.0` | build | `MIT OR Apache-2.0` | https://github.com/comex/rust-shlex |
| `shlex` | `2.0.1` | build | `MIT OR Apache-2.0` | https://github.com/comex/rust-shlex |
| `signal-hook-registry` | `1.4.8` | runtime | `MIT OR Apache-2.0` | https://github.com/vorner/signal-hook |
| `simd_cesu8` | `1.2.0` | runtime | `Apache-2.0 OR MIT` | https://github.com/seancroach/simd_cesu8 |
| `simd-adler32` | `0.3.10` | runtime | `MIT` | https://github.com/mcountryman/simd-adler32 |
| `simdutf8` | `0.1.5` | runtime | `MIT OR Apache-2.0` | https://github.com/rusticstuff/simdutf8 |
| `siphasher` | `1.0.4` | runtime | `MIT OR Apache-2.0` | https://github.com/jedisct1/rust-siphash |
| `slab` | `0.4.12` | runtime | `MIT` | https://github.com/tokio-rs/slab |
| `smallvec` | `1.16.6` | runtime | `MIT OR Apache-2.0` | https://github.com/smallvec/smallvec |
| `socket2` | `0.6.5` | runtime | `MIT OR Apache-2.0` | https://github.com/rust-lang/socket2 |
| `softbuffer` | `0.4.8` | runtime | `MIT OR Apache-2.0` | https://github.com/rust-windowing/softbuffer |
| `soup3` | `0.5.0` | runtime | `MIT` | https://gitlab.gnome.org/World/Rust/soup3-rs |
| `soup3-sys` | `0.5.0` | runtime | `MIT` | https://gitlab.gnome.org/World/Rust/soup3-rs |
| `sqlite-wasm-rs` | `0.6.3` | runtime | `MIT` | https://github.com/Spxg/sqlite-wasm-rs |
| `stable_deref_trait` | `1.2.1` | runtime | `MIT OR Apache-2.0` | https://github.com/storyyeller/stable_deref_trait |
| `static_assertions` | `1.1.0` | runtime | `MIT OR Apache-2.0` | https://github.com/nvzqz/static-assertions-rs |
| `static_vcruntime` | `3.0.0` | build | `MIT OR Apache-2.0 OR Zlib` | https://github.com/ChrisDenton/static_vcruntime |
| `string_cache` | `0.11.0` | runtime | `MIT OR Apache-2.0` | https://github.com/servo/string-cache |
| `string_cache` | `0.9.0` | runtime | `MIT OR Apache-2.0` | https://github.com/servo/string-cache |
| `string_cache_codegen` | `0.11.2` | build | `MIT OR Apache-2.0` | https://github.com/servo/string-cache |
| `string_cache_codegen` | `0.6.1` | build | `MIT OR Apache-2.0` | https://github.com/servo/string-cache |
| `strsim` | `0.11.1` | runtime | `MIT` | https://github.com/rapidfuzz/strsim-rs |
| `subtle` | `2.6.1` | runtime | `BSD-3-Clause` | https://github.com/dalek-cryptography/subtle |
| `swift-rs` | `1.0.9` | runtime | `MIT OR Apache-2.0` | https://github.com/Brendonovich/swift-rs |
| `syn` | `1.0.109` | runtime | `MIT OR Apache-2.0` | https://github.com/dtolnay/syn |
| `syn` | `2.0.119` | runtime | `MIT OR Apache-2.0` | https://github.com/dtolnay/syn |
| `syn` | `3.0.10` | runtime | `MIT OR Apache-2.0` | https://github.com/dtolnay/syn |
| `sync_wrapper` | `1.0.2` | runtime | `Apache-2.0` | https://github.com/Actyx/sync_wrapper |
| `synstructure` | `0.14.0` | runtime | `MIT` | https://github.com/mystor/synstructure |
| `sysinfo` | `0.40.4` | direct | `MIT` | https://github.com/GuillaumeGomez/sysinfo |
| `system-configuration` | `0.7.0` | runtime | `MIT OR Apache-2.0` | https://github.com/mullvad/system-configuration-rs |
| `system-configuration-sys` | `0.6.0` | runtime | `MIT OR Apache-2.0` | https://github.com/mullvad/system-configuration-rs |
| `system-deps` | `6.2.2` | build | `MIT OR Apache-2.0` | https://github.com/gdesmott/system-deps |
| `system-deps` | `7.0.8` | build | `MIT OR Apache-2.0` | https://github.com/gdesmott/system-deps |
| `tao` | `0.37.3` | runtime | `Apache-2.0` | https://github.com/tauri-apps/tao |
| `tao-macros` | `0.1.4` | runtime | `MIT OR Apache-2.0` | https://github.com/tauri-apps/tao |
| `target-lexicon` | `0.12.16` | build | `Apache-2.0 WITH LLVM-exception` | https://github.com/bytecodealliance/target-lexicon |
| `target-lexicon` | `0.13.5` | build | `Apache-2.0 WITH LLVM-exception` | https://github.com/bytecodealliance/target-lexicon |
| `tauri` | `2.12.7` | runtime | `Apache-2.0 OR MIT` | https://github.com/tauri-apps/tauri |
| `tauri-build` | `2.7.6` | build | `Apache-2.0 OR MIT` | https://github.com/tauri-apps/tauri |
| `tauri-codegen` | `2.7.6` | runtime | `Apache-2.0 OR MIT` | https://github.com/tauri-apps/tauri |
| `tauri-macros` | `2.7.6` | runtime | `Apache-2.0 OR MIT` | https://github.com/tauri-apps/tauri |
| `tauri-plugin` | `2.7.4` | build | `Apache-2.0 OR MIT` | https://github.com/tauri-apps/tauri |
| `tauri-plugin-global-shortcut` | `2.4.1` | runtime | `Apache-2.0 OR MIT` | https://github.com/tauri-apps/plugins-workspace |
| `tauri-plugin-single-instance` | `2.5.5` | runtime | `Apache-2.0 OR MIT` | https://github.com/tauri-apps/plugins-workspace |
| `tauri-runtime` | `2.12.4` | runtime | `Apache-2.0 OR MIT` | https://github.com/tauri-apps/tauri |
| `tauri-runtime-wry` | `2.12.5` | runtime | `Apache-2.0 OR MIT` | https://github.com/tauri-apps/tauri |
| `tauri-utils` | `2.10.4` | runtime | `Apache-2.0 OR MIT` | https://github.com/tauri-apps/tauri |
| `tauri-winres` | `0.3.7` | build | `MIT` | https://github.com/tauri-apps/winres |
| `tempfile` | `3.27.0` | runtime | `MIT OR Apache-2.0` | https://github.com/Stebalien/tempfile |
| `tendril` | `0.5.1` | runtime | `MIT OR Apache-2.0` | https://github.com/servo/html5ever |
| `thiserror` | `1.0.69` | runtime | `MIT OR Apache-2.0` | https://github.com/dtolnay/thiserror |
| `thiserror` | `2.0.21` | runtime | `MIT OR Apache-2.0` | https://github.com/dtolnay/thiserror |
| `thiserror-impl` | `1.0.69` | runtime | `MIT OR Apache-2.0` | https://github.com/dtolnay/thiserror |
| `thiserror-impl` | `2.0.21` | runtime | `MIT OR Apache-2.0` | https://github.com/dtolnay/thiserror |
| `thread_local` | `1.1.10` | runtime | `MIT OR Apache-2.0` | https://github.com/Amanieu/thread_local-rs |
| `time` | `0.3.55` | runtime | `MIT OR Apache-2.0` | https://github.com/time-rs/time |
| `time-core` | `0.1.9` | runtime | `MIT OR Apache-2.0` | https://github.com/time-rs/time |
| `time-macros` | `0.2.32` | runtime | `MIT OR Apache-2.0` | https://github.com/time-rs/time |
| `tinystr` | `0.8.5` | runtime | `Unicode-3.0` | https://github.com/unicode-org/icu4x |
| `tinyvec` | `1.13.3` | runtime | `Zlib OR Apache-2.0 OR MIT` | https://github.com/Lokathor/tinyvec |
| `tokio` | `1.54.1` | runtime | `MIT` | https://github.com/tokio-rs/tokio |
| `tokio-macros` | `2.7.2` | runtime | `MIT` | https://github.com/tokio-rs/tokio |
| `tokio-rustls` | `0.26.6` | runtime | `MIT OR Apache-2.0` | https://github.com/rustls/tokio-rustls |
| `tokio-tungstenite` | `0.30.0` | runtime | `MIT` | https://github.com/snapview/tokio-tungstenite |
| `tokio-util` | `0.7.20` | runtime | `MIT` | https://github.com/tokio-rs/tokio |
| `toml` | `0.8.2` | build | `MIT OR Apache-2.0` | https://github.com/toml-rs/toml |
| `toml` | `1.2.3+spec-1.1.0` | runtime | `MIT OR Apache-2.0` | https://github.com/toml-rs/toml |
| `toml_datetime` | `0.6.3` | runtime | `MIT OR Apache-2.0` | https://github.com/toml-rs/toml |
| `toml_datetime` | `1.1.3+spec-1.1.0` | runtime | `MIT OR Apache-2.0` | https://github.com/toml-rs/toml |
| `toml_edit` | `0.19.15` | runtime | `MIT OR Apache-2.0` | https://github.com/toml-rs/toml |
| `toml_edit` | `0.20.2` | runtime | `MIT OR Apache-2.0` | https://github.com/toml-rs/toml |
| `toml_edit` | `0.25.21+spec-1.1.0` | runtime | `MIT OR Apache-2.0` | https://github.com/toml-rs/toml |
| `toml_parser` | `1.1.7+spec-1.1.0` | runtime | `MIT OR Apache-2.0` | https://github.com/toml-rs/toml |
| `toml_writer` | `1.2.0+spec-1.1.0` | runtime | `MIT OR Apache-2.0` | https://github.com/toml-rs/toml |
| `tower` | `0.5.3` | runtime | `MIT` | https://github.com/tower-rs/tower |
| `tower-http` | `0.6.11` | runtime | `MIT` | https://github.com/tower-rs/tower-http |
| `tower-layer` | `0.3.3` | runtime | `MIT` | https://github.com/tower-rs/tower |
| `tower-service` | `0.3.3` | runtime | `MIT` | https://github.com/tower-rs/tower |
| `tracing` | `0.1.44` | runtime | `MIT` | https://github.com/tokio-rs/tracing |
| `tracing-attributes` | `0.1.31` | runtime | `MIT` | https://github.com/tokio-rs/tracing |
| `tracing-core` | `0.1.36` | runtime | `MIT` | https://github.com/tokio-rs/tracing |
| `tracing-log` | `0.2.0` | runtime | `MIT` | https://github.com/tokio-rs/tracing |
| `tracing-subscriber` | `0.3.23` | runtime | `MIT` | https://github.com/tokio-rs/tracing |
| `tray-icon` | `0.25.1` | runtime | `MIT OR Apache-2.0` | https://github.com/tauri-apps/tray-icon |
| `try-lock` | `0.2.5` | runtime | `MIT` | https://github.com/seanmonstar/try-lock |
| `tungstenite` | `0.30.0` | runtime | `MIT OR Apache-2.0` | https://github.com/snapview/tungstenite-rs |
| `typed-path` | `0.13.0` | runtime | `MIT OR Apache-2.0` | https://github.com/chipsenkbeil/typed-path |
| `typeid` | `1.0.3` | runtime | `MIT OR Apache-2.0` | https://github.com/dtolnay/typeid |
| `typenum` | `1.20.1` | runtime | `MIT OR Apache-2.0` | https://github.com/paholg/typenum |
| `uds_windows` | `1.2.1` | runtime | `MIT` | https://github.com/haraldh/rust_uds_windows |
| `unicode-ident` | `1.0.27` | runtime | `(MIT OR Apache-2.0) AND Unicode-3.0` | https://github.com/dtolnay/unicode-ident |
| `unicode-segmentation` | `1.13.3` | runtime | `MIT OR Apache-2.0` | https://github.com/unicode-rs/unicode-segmentation |
| `unicode-width` | `0.2.3` | build | `MIT OR Apache-2.0` | https://github.com/unicode-rs/unicode-width |
| `untrusted` | `0.9.0` | runtime | `ISC` | https://github.com/briansmith/untrusted |
| `url` | `2.5.9` | runtime | `MIT OR Apache-2.0` | https://github.com/servo/rust-url |
| `urlpattern` | `0.6.0` | runtime | `MIT` | https://github.com/denoland/rust-urlpattern |
| `utf_types` | `1.0.0` | runtime | `Apache-2.0 OR MIT` | https://github.com/hsivonen/utf_types |
| `utf8_iter` | `1.1.0` | runtime | `Apache-2.0 OR MIT` | https://github.com/hsivonen/utf8_iter |
| `uuid` | `1.29.3` | runtime | `Apache-2.0 OR MIT` | https://github.com/uuid-rs/uuid |
| `valuable` | `0.1.1` | runtime | `MIT` | https://github.com/tokio-rs/valuable |
| `vcpkg` | `0.2.15` | build | `MIT/Apache-2.0` | https://github.com/mcgoo/vcpkg-rs |
| `version_check` | `0.9.5` | build | `MIT/Apache-2.0` | https://github.com/SergioBenitez/version_check |
| `version-compare` | `0.2.1` | build | `MIT` | https://gitlab.com/timvisee/version-compare |
| `vswhom` | `0.1.0` | build | `MIT` | https://github.com/nabijaczleweli/vswhom.rs |
| `vswhom-sys` | `0.1.3` | build | `MIT` | https://github.com/nabijaczleweli/vswhom-sys.rs |
| `walkdir` | `2.5.1` | runtime | `Unlicense/MIT` | https://github.com/BurntSushi/walkdir |
| `want` | `0.3.2` | runtime | `MIT` | https://github.com/seanmonstar/want |
| `wasapi` | `0.27.0` | runtime | `MIT` | https://github.com/HEnquist/wasapi-rs |
| `wasi` | `0.11.1+wasi-snapshot-preview1` | runtime | `Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT` | https://github.com/bytecodealliance/wasi |
| `wasip2` | `1.0.4+wasi-0.2.12` | runtime | `Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT` | https://github.com/bytecodealliance/wasi-rs |
| `wasm-bindgen` | `0.2.130` | runtime | `MIT OR Apache-2.0` | https://github.com/wasm-bindgen/wasm-bindgen |
| `wasm-bindgen-futures` | `0.4.80` | runtime | `MIT OR Apache-2.0` | https://github.com/wasm-bindgen/wasm-bindgen/tree/master/crates/futures |
| `wasm-bindgen-macro` | `0.2.130` | runtime | `MIT OR Apache-2.0` | https://github.com/wasm-bindgen/wasm-bindgen/tree/master/crates/macro |
| `wasm-bindgen-macro-support` | `0.2.130` | runtime | `MIT OR Apache-2.0` | https://github.com/wasm-bindgen/wasm-bindgen/tree/main/crates/macro-support |
| `wasm-bindgen-shared` | `0.2.130` | runtime | `MIT OR Apache-2.0` | https://github.com/wasm-bindgen/wasm-bindgen/tree/master/crates/shared |
| `wasm-streams` | `0.5.0` | runtime | `MIT OR Apache-2.0` | https://github.com/MattiasBuelens/wasm-streams/ |
| `wayland-backend` | `0.3.17` | runtime | `MIT` | https://github.com/smithay/wayland-rs |
| `wayland-client` | `0.31.15` | runtime | `MIT` | https://github.com/smithay/wayland-rs |
| `wayland-protocols` | `0.32.13` | runtime | `MIT` | https://github.com/smithay/wayland-rs |
| `wayland-protocols-wlr` | `0.3.12` | runtime | `MIT` | https://github.com/smithay/wayland-rs |
| `wayland-scanner` | `0.31.11` | runtime | `MIT` | https://github.com/smithay/wayland-rs |
| `wayland-server` | `0.31.14` | runtime | `MIT` | https://github.com/smithay/wayland-rs |
| `wayland-sys` | `0.31.11` | runtime | `MIT` | https://github.com/smithay/wayland-rs |
| `web_atoms` | `0.2.6` | runtime | `MIT OR Apache-2.0` | https://github.com/servo/html5ever |
| `web_atoms` | `0.3.0` | runtime | `MIT OR Apache-2.0` | https://github.com/servo/html5ever |
| `web-sys` | `0.3.107` | runtime | `MIT OR Apache-2.0` | https://github.com/wasm-bindgen/wasm-bindgen/tree/master/crates/web-sys |
| `web-time` | `1.1.0` | runtime | `MIT OR Apache-2.0` | https://github.com/daxpedda/web-time |
| `webkit2gtk` | `2.0.2` | runtime | `MIT` | https://github.com/tauri-apps/webkit2gtk-rs |
| `webkit2gtk-sys` | `2.0.2` | runtime | `MIT` | https://github.com/tauri-apps/webkit2gtk-rs |
| `webpki-root-certs` | `1.0.12` | runtime | `CDLA-Permissive-2.0` | https://github.com/rustls/webpki-roots |
| `webview2-com` | `0.39.1` | runtime | `MIT` | https://github.com/wravery/webview2-rs |
| `webview2-com-macros` | `0.8.1` | runtime | `MIT` | https://github.com/wravery/webview2-rs |
| `webview2-com-sys` | `0.39.1` | runtime | `MIT` | https://github.com/wravery/webview2-rs |
| `widestring` | `1.2.1` | runtime | `MIT OR Apache-2.0` | https://github.com/VoidStarKat/widestring-rs |
| `winapi` | `0.3.9` | runtime | `MIT/Apache-2.0` | https://github.com/retep998/winapi-rs |
| `winapi-i686-pc-windows-gnu` | `0.4.0` | runtime | `MIT/Apache-2.0` | https://github.com/retep998/winapi-rs |
| `winapi-util` | `0.1.11` | runtime | `Unlicense OR MIT` | https://github.com/BurntSushi/winapi-util |
| `winapi-x86_64-pc-windows-gnu` | `0.4.0` | runtime | `MIT/Apache-2.0` | https://github.com/retep998/winapi-rs |
| `window-vibrancy` | `0.8.1` | runtime | `Apache-2.0 OR MIT` | https://github.com/tauri-apps/tauri-plugin-vibrancy |
| `windows` | `0.62.2` | runtime | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows_aarch64_gnullvm` | `0.42.2` | runtime | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows_aarch64_gnullvm` | `0.52.6` | runtime | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows_aarch64_gnullvm` | `0.53.1` | runtime | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows_aarch64_msvc` | `0.42.2` | runtime | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows_aarch64_msvc` | `0.52.6` | runtime | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows_aarch64_msvc` | `0.53.1` | runtime | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows_i686_gnu` | `0.42.2` | runtime | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows_i686_gnu` | `0.52.6` | runtime | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows_i686_gnu` | `0.53.1` | runtime | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows_i686_gnullvm` | `0.52.6` | runtime | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows_i686_gnullvm` | `0.53.1` | runtime | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows_i686_msvc` | `0.42.2` | runtime | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows_i686_msvc` | `0.52.6` | runtime | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows_i686_msvc` | `0.53.1` | runtime | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows_x86_64_gnu` | `0.42.2` | runtime | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows_x86_64_gnu` | `0.52.6` | runtime | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows_x86_64_gnu` | `0.53.1` | runtime | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows_x86_64_gnullvm` | `0.42.2` | runtime | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows_x86_64_gnullvm` | `0.52.6` | runtime | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows_x86_64_gnullvm` | `0.53.1` | runtime | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows_x86_64_msvc` | `0.42.2` | runtime | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows_x86_64_msvc` | `0.52.6` | runtime | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows_x86_64_msvc` | `0.53.1` | runtime | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows-collections` | `0.3.2` | runtime | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows-core` | `0.62.2` | runtime | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows-future` | `0.3.2` | runtime | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows-implement` | `0.60.2` | runtime | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows-interface` | `0.59.3` | runtime | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows-link` | `0.2.1` | runtime | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows-numerics` | `0.3.1` | runtime | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows-registry` | `0.6.1` | runtime | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows-result` | `0.4.1` | runtime | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows-strings` | `0.5.1` | runtime | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows-sys` | `0.45.0` | runtime | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows-sys` | `0.52.0` | runtime | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows-sys` | `0.59.0` | runtime | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows-sys` | `0.60.2` | runtime | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows-sys` | `0.61.2` | runtime | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows-targets` | `0.42.2` | runtime | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows-targets` | `0.52.6` | runtime | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows-targets` | `0.53.5` | runtime | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows-threading` | `0.2.1` | runtime | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows-version` | `0.1.7` | runtime | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `winnow` | `0.5.40` | runtime | `MIT` | https://github.com/winnow-rs/winnow |
| `winnow` | `1.0.5` | runtime | `MIT` | https://github.com/winnow-rs/winnow |
| `winreg` | `0.56.0` | build | `MIT` | https://github.com/gentoo90/winreg-rs |
| `wit-bindgen` | `0.57.1` | runtime | `Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT` | https://github.com/bytecodealliance/wit-bindgen |
| `writeable` | `0.6.4` | runtime | `Unicode-3.0` | https://github.com/unicode-org/icu4x |
| `wry` | `0.57.3` | runtime | `Apache-2.0 OR MIT` | https://github.com/tauri-apps/wry |
| `x11` | `2.21.0` | runtime | `MIT` | https://github.com/AltF02/x11-rs |
| `x11-dl` | `2.21.0` | runtime | `MIT` | https://github.com/AltF02/x11-rs |
| `x11rb` | `0.13.2` | runtime | `MIT OR Apache-2.0` | https://github.com/psychon/x11rb |
| `x11rb-protocol` | `0.13.2` | runtime | `MIT OR Apache-2.0` | https://github.com/psychon/x11rb |
| `xcap` | `0.9.10` | runtime | `Apache-2.0` | https://github.com/nashaofu/xcap |
| `xcb` | `1.7.1` | runtime | `MIT` | https://github.com/rust-x-bindings/rust-xcb |
| `xdg-home` | `1.3.0` | runtime | `MIT` | https://github.com/zeenix/xdg-home |
| `xkeysym` | `0.2.1` | runtime | `MIT OR Apache-2.0 OR Zlib` | https://github.com/notgull/xkeysym |
| `xml-rs` | `0.8.29` | build | `MIT` | https://github.com/kornelski/xml-rs |
| `yoke` | `0.8.4` | runtime | `Unicode-3.0` | https://github.com/unicode-org/icu4x |
| `yoke-derive` | `0.8.4` | runtime | `Unicode-3.0` | https://github.com/unicode-org/icu4x |
| `zbus` | `4.4.0` | runtime | `MIT` | https://github.com/dbus2/zbus/ |
| `zbus` | `5.19.0` | runtime | `MIT` | https://github.com/z-galaxy/zbus/ |
| `zbus` | `6.5.0` | runtime | `MIT` | https://github.com/z-galaxy/zbus/ |
| `zbus_macros` | `4.4.0` | runtime | `MIT` | https://github.com/dbus2/zbus/ |
| `zbus_macros` | `5.19.0` | runtime | `MIT` | https://github.com/z-galaxy/zbus/ |
| `zbus_macros` | `6.5.0` | runtime | `MIT` | https://github.com/z-galaxy/zbus/ |
| `zbus_names` | `3.0.0` | runtime | `MIT` | https://github.com/dbus2/zbus/ |
| `zbus_names` | `4.3.5` | runtime | `MIT` | https://github.com/z-galaxy/zbus/ |
| `zbus_utils` | `6.1.0` | runtime | `MIT` | https://github.com/z-galaxy/zbus/ |
| `zcheapstr` | `1.4.0` | runtime | `MIT` | https://github.com/z-galaxy/zcheapstr/ |
| `zerocopy` | `0.8.65` | runtime | `BSD-2-Clause OR Apache-2.0 OR MIT` | https://github.com/google/zerocopy |
| `zerocopy-derive` | `0.8.65` | runtime | `BSD-2-Clause OR Apache-2.0 OR MIT` | https://github.com/google/zerocopy |
| `zerofrom` | `0.1.8` | runtime | `Unicode-3.0` | https://github.com/unicode-org/icu4x |
| `zerofrom-derive` | `0.1.8` | runtime | `Unicode-3.0` | https://github.com/unicode-org/icu4x |
| `zeroize` | `1.9.2` | runtime | `Apache-2.0 OR MIT` | https://github.com/RustCrypto/utils |
| `zeroize_derive` | `1.5.0` | runtime | `Apache-2.0 OR MIT` | https://github.com/RustCrypto/utils |
| `zerotrie` | `0.2.5` | runtime | `Unicode-3.0` | https://github.com/unicode-org/icu4x |
| `zerovec` | `0.11.9` | runtime | `Unicode-3.0` | https://github.com/unicode-org/icu4x |
| `zerovec-derive` | `0.11.7` | runtime | `Unicode-3.0` | https://github.com/unicode-org/icu4x |
| `zip` | `9.9.0` | runtime | `MIT OR Apache-2.0` | https://github.com/zip-rs/zip2 |
| `zlib-rs` | `0.6.9` | runtime | `Zlib` | https://github.com/trifectatechfoundation/zlib-rs |
| `zmij` | `1.0.23` | runtime | `MIT` | https://github.com/dtolnay/zmij |
| `zopfli` | `0.8.4` | runtime | `Apache-2.0` | https://github.com/zopfli-rs/zopfli |
| `zruntime` | `0.2.4` | runtime | `MIT` | https://github.com/z-galaxy/zruntime |
| `zune-core` | `0.5.3` | runtime | `MIT OR Apache-2.0 OR Zlib` | https://github.com/etemesi254/zune-image |
| `zune-jpeg` | `0.5.15` | runtime | `MIT OR Apache-2.0 OR Zlib` | https://github.com/etemesi254/zune-image/tree/dev/crates/zune-jpeg |
| `zvariant` | `4.2.0` | runtime | `MIT` | https://github.com/dbus2/zbus/ |
| `zvariant` | `5.15.1` | runtime | `MIT` | https://github.com/z-galaxy/zbus/ |
| `zvariant_derive` | `4.2.0` | runtime | `MIT` | https://github.com/dbus2/zbus/ |
| `zvariant_derive` | `5.15.1` | runtime | `MIT` | https://github.com/z-galaxy/zbus/ |
| `zvariant_utils` | `2.1.0` | runtime | `MIT` | https://github.com/dbus2/zbus/ |
| `zvariant_utils` | `4.2.0` | runtime | `MIT` | https://github.com/z-galaxy/zbus/ |

</details>

---

## 6. Frontend / npm Third-Party Dependencies

Summary from `package-lock.json` & `node_modules/`: **375 package entries** (367 unique packages): **128 production packages** (bundled into `dist/`) and **247 development/build/test packages** (not distributed in release installers).

### 6.1 Direct Production npm Dependencies (10 packages)

| Package | Version | License (SPDX) | Repository |
| :--- | :--- | :--- | :--- |
| `@tauri-apps/api` | `2.12.5` | `Apache-2.0 OR MIT` | https://github.com/tauri-apps/tauri |
| `katex` | `0.16.47` | `MIT` | https://github.com/KaTeX/KaTeX |
| `lucide-react` | `0.511.0` | `ISC` | https://github.com/lucide-icons/lucide |
| `react` | `19.3.1` | `MIT` | https://github.com/react/react |
| `react-dom` | `19.3.1` | `MIT` | https://github.com/react/react |
| `react-markdown` | `10.1.0` | `MIT` | https://github.com/remarkjs/react-markdown |
| `rehype-katex` | `7.0.1` | `MIT` | https://github.com/remarkjs/remark-math/tree/main/packages/rehype-katex |
| `rehype-sanitize` | `6.0.0` | `MIT` | https://github.com/rehypejs/rehype-sanitize |
| `remark-gfm` | `4.0.1` | `MIT` | https://github.com/remarkjs/remark-gfm |
| `remark-math` | `6.0.0` | `MIT` | https://github.com/remarkjs/remark-math/tree/main/packages/remark-math |

### 6.2 Transitive Production npm Dependencies (118 packages)

<details>
<summary>Expand complete table of all 118 transitive production npm packages</summary>

| Package | Version | License (SPDX) | Repository |
| :--- | :--- | :--- | :--- |
| `@types/debug` | `4.1.13` | `MIT` | https://github.com/DefinitelyTyped/DefinitelyTyped |
| `@types/estree` | `1.0.11` | `MIT` | https://github.com/DefinitelyTyped/DefinitelyTyped |
| `@types/estree-jsx` | `1.0.5` | `MIT` | https://github.com/DefinitelyTyped/DefinitelyTyped |
| `@types/hast` | `3.0.5` | `MIT` | https://github.com/DefinitelyTyped/DefinitelyTyped |
| `@types/katex` | `0.16.8` | `MIT` | https://github.com/DefinitelyTyped/DefinitelyTyped |
| `@types/mdast` | `4.0.4` | `MIT` | https://github.com/DefinitelyTyped/DefinitelyTyped |
| `@types/ms` | `2.1.0` | `MIT` | https://github.com/DefinitelyTyped/DefinitelyTyped |
| `@types/react` | `19.3.1` | `MIT` | https://github.com/DefinitelyTyped/DefinitelyTyped |
| `@types/unist` | `2.0.11` | `MIT` | https://github.com/DefinitelyTyped/DefinitelyTyped |
| `@types/unist` | `3.0.3` | `MIT` | https://github.com/DefinitelyTyped/DefinitelyTyped |
| `@ungap/structured-clone` | `1.4.0` | `ISC` | https://github.com/ungap/structured-clone |
| `bail` | `2.0.2` | `MIT` | https://github.com/wooorm/bail |
| `ccount` | `2.0.1` | `MIT` | https://github.com/wooorm/ccount |
| `character-entities` | `2.0.2` | `MIT` | https://github.com/wooorm/character-entities |
| `character-entities-html4` | `2.1.0` | `MIT` | https://github.com/wooorm/character-entities-html4 |
| `character-entities-legacy` | `3.0.0` | `MIT` | https://github.com/wooorm/character-entities-legacy |
| `character-reference-invalid` | `2.0.1` | `MIT` | https://github.com/wooorm/character-reference-invalid |
| `comma-separated-tokens` | `2.0.3` | `MIT` | https://github.com/wooorm/comma-separated-tokens |
| `commander` | `8.3.0` | `MIT` | https://github.com/tj/commander.js |
| `csstype` | `3.2.4` | `MIT` | https://github.com/frenic/csstype |
| `debug` | `4.4.3` | `MIT` | git://github.com/debug-js/debug |
| `decode-named-character-reference` | `1.3.0` | `MIT` | https://github.com/wooorm/decode-named-character-reference |
| `dequal` | `2.0.3` | `MIT` | https://github.com/lukeed/dequal |
| `devlop` | `1.1.0` | `MIT` | https://github.com/wooorm/devlop |
| `entities` | `9.0.0` | `BSD-2-Clause` | https://github.com/fb55/entities |
| `escape-string-regexp` | `5.0.0` | `MIT` | https://github.com/sindresorhus/escape-string-regexp |
| `estree-util-is-identifier-name` | `3.0.0` | `MIT` | https://github.com/syntax-tree/estree-util-is-identifier-name |
| `extend` | `3.0.2` | `MIT` | https://github.com/justmoon/node-extend |
| `hast-util-from-dom` | `5.0.1` | `ISC` | https://github.com/syntax-tree/hast-util-from-dom |
| `hast-util-from-html` | `2.1.0` | `MIT` | https://github.com/syntax-tree/hast-util-from-html |
| `hast-util-from-html-isomorphic` | `2.0.0` | `MIT` | https://github.com/syntax-tree/hast-util-from-html-isomorphic |
| `hast-util-from-parse5` | `8.0.4` | `MIT` | https://github.com/syntax-tree/hast-util-from-parse5 |
| `hast-util-parse-selector` | `4.0.0` | `MIT` | https://github.com/syntax-tree/hast-util-parse-selector |
| `hast-util-sanitize` | `5.0.2` | `MIT` | https://github.com/syntax-tree/hast-util-sanitize |
| `hast-util-to-jsx-runtime` | `2.3.7` | `MIT` | https://github.com/syntax-tree/hast-util-to-jsx-runtime |
| `hast-util-to-text` | `4.0.5` | `MIT` | https://github.com/syntax-tree/hast-util-to-text |
| `hast-util-whitespace` | `3.0.0` | `MIT` | https://github.com/syntax-tree/hast-util-whitespace |
| `hastscript` | `9.0.3` | `MIT` | https://github.com/syntax-tree/hastscript |
| `html-url-attributes` | `3.0.1` | `MIT` | https://github.com/rehypejs/rehype-minify/tree/main/packages/html-url-attributes |
| `inline-style-parser` | `0.2.9` | `MIT` | https://github.com/remarkablemark/inline-style-parser |
| `is-alphabetical` | `2.0.1` | `MIT` | https://github.com/wooorm/is-alphabetical |
| `is-alphanumerical` | `2.0.1` | `MIT` | https://github.com/wooorm/is-alphanumerical |
| `is-decimal` | `2.0.1` | `MIT` | https://github.com/wooorm/is-decimal |
| `is-hexadecimal` | `2.0.1` | `MIT` | https://github.com/wooorm/is-hexadecimal |
| `is-plain-obj` | `4.1.0` | `MIT` | https://github.com/sindresorhus/is-plain-obj |
| `longest-streak` | `3.1.0` | `MIT` | https://github.com/wooorm/longest-streak |
| `markdown-table` | `3.1.0` | `MIT` | https://github.com/wooorm/markdown-table |
| `mdast-util-find-and-replace` | `3.0.5` | `MIT` | https://github.com/syntax-tree/mdast-util-find-and-replace |
| `mdast-util-from-markdown` | `2.1.0` | `MIT` | https://github.com/syntax-tree/mdast-util-from-markdown |
| `mdast-util-gfm` | `3.1.0` | `MIT` | https://github.com/syntax-tree/mdast-util-gfm |
| `mdast-util-gfm-autolink-literal` | `2.1.2` | `MIT` | https://github.com/syntax-tree/mdast-util-gfm-autolink-literal |
| `mdast-util-gfm-footnote` | `2.1.0` | `MIT` | https://github.com/syntax-tree/mdast-util-gfm-footnote |
| `mdast-util-gfm-strikethrough` | `2.0.1` | `MIT` | https://github.com/syntax-tree/mdast-util-gfm-strikethrough |
| `mdast-util-gfm-table` | `2.0.1` | `MIT` | https://github.com/syntax-tree/mdast-util-gfm-table |
| `mdast-util-gfm-task-list-item` | `2.0.1` | `MIT` | https://github.com/syntax-tree/mdast-util-gfm-task-list-item |
| `mdast-util-math` | `3.0.0` | `MIT` | https://github.com/syntax-tree/mdast-util-math |
| `mdast-util-mdx-expression` | `2.0.1` | `MIT` | https://github.com/syntax-tree/mdast-util-mdx-expression |
| `mdast-util-mdx-jsx` | `3.2.2` | `MIT` | https://github.com/syntax-tree/mdast-util-mdx-jsx |
| `mdast-util-mdxjs-esm` | `2.0.1` | `MIT` | https://github.com/syntax-tree/mdast-util-mdxjs-esm |
| `mdast-util-phrasing` | `4.1.0` | `MIT` | https://github.com/syntax-tree/mdast-util-phrasing |
| `mdast-util-to-hast` | `13.2.2` | `MIT` | https://github.com/syntax-tree/mdast-util-to-hast |
| `mdast-util-to-markdown` | `2.2.4` | `MIT` | https://github.com/syntax-tree/mdast-util-to-markdown |
| `mdast-util-to-string` | `4.0.0` | `MIT` | https://github.com/syntax-tree/mdast-util-to-string |
| `micromark` | `4.0.3` | `MIT` | https://github.com/micromark/micromark/tree/main/packages/micromark |
| `micromark-core-commonmark` | `2.0.4` | `MIT` | https://github.com/micromark/micromark/tree/main/packages/micromark-core-commonmark |
| `micromark-extension-gfm` | `3.0.0` | `MIT` | https://github.com/micromark/micromark-extension-gfm |
| `micromark-extension-gfm-autolink-literal` | `2.1.0` | `MIT` | https://github.com/micromark/micromark-extension-gfm-autolink-literal |
| `micromark-extension-gfm-footnote` | `2.1.0` | `MIT` | https://github.com/micromark/micromark-extension-gfm-footnote |
| `micromark-extension-gfm-strikethrough` | `2.1.0` | `MIT` | https://github.com/micromark/micromark-extension-gfm-strikethrough |
| `micromark-extension-gfm-table` | `2.1.2` | `MIT` | https://github.com/micromark/micromark-extension-gfm-table |
| `micromark-extension-gfm-tagfilter` | `2.0.0` | `MIT` | https://github.com/micromark/micromark-extension-gfm-tagfilter |
| `micromark-extension-gfm-task-list-item` | `2.1.0` | `MIT` | https://github.com/micromark/micromark-extension-gfm-task-list-item |
| `micromark-extension-math` | `3.1.0` | `MIT` | https://github.com/micromark/micromark-extension-math |
| `micromark-factory-destination` | `2.0.1` | `MIT` | https://github.com/micromark/micromark/tree/main/packages/micromark-factory-destination |
| `micromark-factory-label` | `2.0.1` | `MIT` | https://github.com/micromark/micromark/tree/main/packages/micromark-factory-label |
| `micromark-factory-space` | `2.1.0` | `MIT` | https://github.com/micromark/micromark/tree/main/packages/micromark-factory-space |
| `micromark-factory-title` | `2.0.1` | `MIT` | https://github.com/micromark/micromark/tree/main/packages/micromark-factory-title |
| `micromark-factory-whitespace` | `2.0.1` | `MIT` | https://github.com/micromark/micromark/tree/main/packages/micromark-factory-whitespace |
| `micromark-util-character` | `2.1.1` | `MIT` | https://github.com/micromark/micromark/tree/main/packages/micromark-util-character |
| `micromark-util-chunked` | `2.0.1` | `MIT` | https://github.com/micromark/micromark/tree/main/packages/micromark-util-chunked |
| `micromark-util-classify-character` | `2.0.1` | `MIT` | https://github.com/micromark/micromark/tree/main/packages/micromark-util-classify-character |
| `micromark-util-combine-extensions` | `2.0.1` | `MIT` | https://github.com/micromark/micromark/tree/main/packages/micromark-util-combine-extensions |
| `micromark-util-decode-numeric-character-reference` | `2.0.2` | `MIT` | https://github.com/micromark/micromark/tree/main/packages/micromark-util-decode-numeric-character-reference |
| `micromark-util-decode-string` | `2.0.1` | `MIT` | https://github.com/micromark/micromark/tree/main/packages/micromark-util-decode-string |
| `micromark-util-edit-map` | `1.0.0` | `MIT` | https://github.com/micromark/micromark/tree/main/packages/micromark-util-edit-map |
| `micromark-util-encode` | `2.0.1` | `MIT` | https://github.com/micromark/micromark/tree/main/packages/micromark-util-encode |
| `micromark-util-html-tag-name` | `2.0.1` | `MIT` | https://github.com/micromark/micromark/tree/main/packages/micromark-util-html-tag-name |
| `micromark-util-normalize-identifier` | `2.0.1` | `MIT` | https://github.com/micromark/micromark/tree/main/packages/micromark-util-normalize-identifier |
| `micromark-util-resolve-all` | `2.0.1` | `MIT` | https://github.com/micromark/micromark/tree/main/packages/micromark-util-resolve-all |
| `micromark-util-sanitize-uri` | `2.0.1` | `MIT` | https://github.com/micromark/micromark/tree/main/packages/micromark-util-sanitize-uri |
| `micromark-util-subtokenize` | `2.1.0` | `MIT` | https://github.com/micromark/micromark/tree/main/packages/micromark-util-subtokenize |
| `micromark-util-symbol` | `2.0.1` | `MIT` | https://github.com/micromark/micromark/tree/main/packages/micromark-util-symbol |
| `micromark-util-types` | `2.0.3` | `MIT` | https://github.com/micromark/micromark/tree/main/packages/micromark-util-types |
| `ms` | `2.1.3` | `MIT` | https://github.com/vercel/ms |
| `parse-entities` | `4.0.2` | `MIT` | https://github.com/wooorm/parse-entities |
| `parse5` | `8.1.1` | `MIT` | git://github.com/inikulin/parse5 |
| `property-information` | `7.2.0` | `MIT` | https://github.com/wooorm/property-information |
| `remark-parse` | `11.0.0` | `MIT` | https://github.com/remarkjs/remark/tree/main/packages/remark-parse |
| `remark-rehype` | `11.1.2` | `MIT` | https://github.com/remarkjs/remark-rehype |
| `remark-stringify` | `11.0.0` | `MIT` | https://github.com/remarkjs/remark/tree/main/packages/remark-stringify |
| `scheduler` | `0.28.0` | `MIT` | https://github.com/react/react |
| `space-separated-tokens` | `2.0.2` | `MIT` | https://github.com/wooorm/space-separated-tokens |
| `stringify-entities` | `4.0.5` | `MIT` | https://github.com/wooorm/stringify-entities |
| `style-to-object` | `2.0.2` | `MIT` | https://github.com/remarkablemark/style-to-object |
| `trim-lines` | `3.0.1` | `MIT` | https://github.com/wooorm/trim-lines |
| `trough` | `2.2.0` | `MIT` | https://github.com/wooorm/trough |
| `unified` | `11.0.5` | `MIT` | https://github.com/unifiedjs/unified |
| `unist-util-is` | `6.0.1` | `MIT` | https://github.com/syntax-tree/unist-util-is |
| `unist-util-position` | `5.0.0` | `MIT` | https://github.com/syntax-tree/unist-util-position |
| `unist-util-remove-position` | `5.0.0` | `MIT` | https://github.com/syntax-tree/unist-util-remove-position |
| `unist-util-stringify-position` | `4.0.0` | `MIT` | https://github.com/syntax-tree/unist-util-stringify-position |
| `unist-util-visit` | `5.2.0` | `MIT` | https://github.com/syntax-tree/unist-util-visit |
| `unist-util-visit-parents` | `6.1.0` | `MIT` | https://github.com/syntax-tree/unist-util-visit-parents |
| `vfile` | `6.0.3` | `MIT` | https://github.com/vfile/vfile |
| `vfile-location` | `5.0.4` | `MIT` | https://github.com/vfile/vfile-location |
| `vfile-message` | `4.0.4` | `MIT` | https://github.com/vfile/vfile-message |
| `web-namespaces` | `2.0.1` | `MIT` | https://github.com/wooorm/web-namespaces |
| `zwitch` | `2.0.4` | `MIT` | https://github.com/wooorm/zwitch |

</details>

### 6.3 Development & Build-Time npm Dependencies (247 packages — Not Shipped in Release Binaries)

<details>
<summary>Expand complete table of all 247 development/build/test npm packages</summary>

| Package | Version | Direct / Transitive | License (SPDX) |
| :--- | :--- | :--- | :--- |
| `@asamuzakjp/css-color` | `3.2.0` | transitive | `MIT` |
| `@babel/code-frame` | `7.29.7` | transitive | `MIT` |
| `@babel/compat-data` | `7.29.7` | transitive | `MIT` |
| `@babel/core` | `7.29.13` | transitive | `MIT` |
| `@babel/generator` | `7.29.15` | transitive | `MIT` |
| `@babel/helper-compilation-targets` | `7.29.13` | transitive | `MIT` |
| `@babel/helper-globals` | `7.29.7` | transitive | `MIT` |
| `@babel/helper-module-imports` | `7.29.7` | transitive | `MIT` |
| `@babel/helper-module-transforms` | `7.29.14` | transitive | `MIT` |
| `@babel/helper-plugin-utils` | `7.29.7` | transitive | `MIT` |
| `@babel/helper-string-parser` | `7.29.15` | transitive | `MIT` |
| `@babel/helper-validator-identifier` | `7.29.7` | transitive | `MIT` |
| `@babel/helper-validator-option` | `7.29.7` | transitive | `MIT` |
| `@babel/helpers` | `7.29.15` | transitive | `MIT` |
| `@babel/parser` | `7.29.15` | transitive | `MIT` |
| `@babel/plugin-transform-react-jsx-self` | `7.29.7` | transitive | `MIT` |
| `@babel/plugin-transform-react-jsx-source` | `7.29.7` | transitive | `MIT` |
| `@babel/runtime` | `7.29.15` | transitive | `MIT` |
| `@babel/template` | `7.29.7` | transitive | `MIT` |
| `@babel/traverse` | `7.29.15` | transitive | `MIT` |
| `@babel/types` | `7.29.15` | transitive | `MIT` |
| `@csstools/color-helpers` | `5.1.0` | transitive | `MIT-0` |
| `@csstools/css-calc` | `2.1.4` | transitive | `MIT` |
| `@csstools/css-color-parser` | `3.1.0` | transitive | `MIT` |
| `@csstools/css-parser-algorithms` | `3.0.5` | transitive | `MIT` |
| `@csstools/css-tokenizer` | `3.0.4` | transitive | `MIT` |
| `@emnapi/core` | `1.11.3` | transitive | `MIT` |
| `@emnapi/runtime` | `1.11.3` | transitive | `MIT` |
| `@emnapi/wasi-threads` | `1.2.3` | transitive | `MIT` |
| `@esbuild/aix-ppc64` | `0.25.12` | transitive | `MIT` |
| `@esbuild/android-arm` | `0.25.12` | transitive | `MIT` |
| `@esbuild/android-arm64` | `0.25.12` | transitive | `MIT` |
| `@esbuild/android-x64` | `0.25.12` | transitive | `MIT` |
| `@esbuild/darwin-arm64` | `0.25.12` | transitive | `MIT` |
| `@esbuild/darwin-x64` | `0.25.12` | transitive | `MIT` |
| `@esbuild/freebsd-arm64` | `0.25.12` | transitive | `MIT` |
| `@esbuild/freebsd-x64` | `0.25.12` | transitive | `MIT` |
| `@esbuild/linux-arm` | `0.25.12` | transitive | `MIT` |
| `@esbuild/linux-arm64` | `0.25.12` | transitive | `MIT` |
| `@esbuild/linux-ia32` | `0.25.12` | transitive | `MIT` |
| `@esbuild/linux-loong64` | `0.25.12` | transitive | `MIT` |
| `@esbuild/linux-mips64el` | `0.25.12` | transitive | `MIT` |
| `@esbuild/linux-ppc64` | `0.25.12` | transitive | `MIT` |
| `@esbuild/linux-riscv64` | `0.25.12` | transitive | `MIT` |
| `@esbuild/linux-s390x` | `0.25.12` | transitive | `MIT` |
| `@esbuild/linux-x64` | `0.25.12` | transitive | `MIT` |
| `@esbuild/netbsd-arm64` | `0.25.12` | transitive | `MIT` |
| `@esbuild/netbsd-x64` | `0.25.12` | transitive | `MIT` |
| `@esbuild/openbsd-arm64` | `0.25.12` | transitive | `MIT` |
| `@esbuild/openbsd-x64` | `0.25.12` | transitive | `MIT` |
| `@esbuild/openharmony-arm64` | `0.25.12` | transitive | `MIT` |
| `@esbuild/sunos-x64` | `0.25.12` | transitive | `MIT` |
| `@esbuild/win32-arm64` | `0.25.12` | transitive | `MIT` |
| `@esbuild/win32-ia32` | `0.25.12` | transitive | `MIT` |
| `@esbuild/win32-x64` | `0.25.12` | transitive | `MIT` |
| `@jridgewell/gen-mapping` | `0.3.13` | transitive | `MIT` |
| `@jridgewell/remapping` | `2.3.5` | transitive | `MIT` |
| `@jridgewell/resolve-uri` | `3.1.3` | transitive | `MIT` |
| `@jridgewell/sourcemap-codec` | `1.6.0` | transitive | `MIT` |
| `@jridgewell/trace-mapping` | `0.3.31` | transitive | `MIT` |
| `@napi-rs/wasm-runtime` | `1.2.2` | transitive | `MIT` |
| `@rolldown/pluginutils` | `1.0.0-beta.27` | transitive | `MIT` |
| `@rollup/rollup-android-arm-eabi` | `4.68.8` | transitive | `MIT` |
| `@rollup/rollup-android-arm64` | `4.68.8` | transitive | `MIT` |
| `@rollup/rollup-android-x64` | `4.68.8` | transitive | `MIT` |
| `@rollup/rollup-darwin-arm64` | `4.68.8` | transitive | `MIT` |
| `@rollup/rollup-darwin-x64` | `4.68.8` | transitive | `MIT` |
| `@rollup/rollup-freebsd-arm64` | `4.68.8` | transitive | `MIT` |
| `@rollup/rollup-freebsd-x64` | `4.68.8` | transitive | `MIT` |
| `@rollup/rollup-linux-arm-gnueabihf` | `4.68.8` | transitive | `MIT` |
| `@rollup/rollup-linux-arm-musleabihf` | `4.68.8` | transitive | `MIT` |
| `@rollup/rollup-linux-arm64-gnu` | `4.68.8` | transitive | `MIT` |
| `@rollup/rollup-linux-arm64-musl` | `4.68.8` | transitive | `MIT` |
| `@rollup/rollup-linux-loong64-gnu` | `4.68.8` | transitive | `MIT` |
| `@rollup/rollup-linux-loong64-musl` | `4.68.8` | transitive | `MIT` |
| `@rollup/rollup-linux-ppc64-gnu` | `4.68.8` | transitive | `MIT` |
| `@rollup/rollup-linux-ppc64-musl` | `4.68.8` | transitive | `MIT` |
| `@rollup/rollup-linux-riscv64-gnu` | `4.68.8` | transitive | `MIT` |
| `@rollup/rollup-linux-riscv64-musl` | `4.68.8` | transitive | `MIT` |
| `@rollup/rollup-linux-s390x-gnu` | `4.68.8` | transitive | `MIT` |
| `@rollup/rollup-linux-x64-gnu` | `4.68.8` | transitive | `MIT` |
| `@rollup/rollup-linux-x64-musl` | `4.68.8` | transitive | `MIT` |
| `@rollup/rollup-openbsd-x64` | `4.68.8` | transitive | `MIT` |
| `@rollup/rollup-openharmony-arm64` | `4.68.8` | transitive | `MIT` |
| `@rollup/rollup-win32-arm64-msvc` | `4.68.8` | transitive | `MIT` |
| `@rollup/rollup-win32-ia32-msvc` | `4.68.8` | transitive | `MIT` |
| `@rollup/rollup-win32-x64-gnu` | `4.68.8` | transitive | `MIT` |
| `@rollup/rollup-win32-x64-msvc` | `4.68.8` | transitive | `MIT` |
| `@tailwindcss/node` | `4.3.5` | transitive | `MIT` |
| `@tailwindcss/oxide` | `4.3.5` | transitive | `MIT` |
| `@tailwindcss/oxide-android-arm64` | `4.3.5` | transitive | `MIT` |
| `@tailwindcss/oxide-darwin-arm64` | `4.3.5` | transitive | `MIT` |
| `@tailwindcss/oxide-darwin-x64` | `4.3.5` | transitive | `MIT` |
| `@tailwindcss/oxide-freebsd-x64` | `4.3.5` | transitive | `MIT` |
| `@tailwindcss/oxide-linux-arm-gnueabihf` | `4.3.5` | transitive | `MIT` |
| `@tailwindcss/oxide-linux-arm64-gnu` | `4.3.5` | transitive | `MIT` |
| `@tailwindcss/oxide-linux-arm64-musl` | `4.3.5` | transitive | `MIT` |
| `@tailwindcss/oxide-linux-x64-gnu` | `4.3.5` | transitive | `MIT` |
| `@tailwindcss/oxide-linux-x64-musl` | `4.3.5` | transitive | `MIT` |
| `@tailwindcss/oxide-wasm32-wasi` | `4.3.5` | transitive | `MIT` |
| `@tailwindcss/oxide-win32-arm64-msvc` | `4.3.5` | transitive | `MIT` |
| `@tailwindcss/oxide-win32-x64-msvc` | `4.3.5` | transitive | `MIT` |
| `@tailwindcss/vite` | `4.3.5` | direct-dev | `MIT` |
| `@tauri-apps/cli` | `2.12.6` | direct-dev | `Apache-2.0 OR MIT` |
| `@tauri-apps/cli-darwin-arm64` | `2.12.6` | transitive | `Apache-2.0 OR MIT` |
| `@tauri-apps/cli-darwin-x64` | `2.12.6` | transitive | `Apache-2.0 OR MIT` |
| `@tauri-apps/cli-linux-arm-gnueabihf` | `2.12.6` | transitive | `Apache-2.0 OR MIT` |
| `@tauri-apps/cli-linux-arm64-gnu` | `2.12.6` | transitive | `Apache-2.0 OR MIT` |
| `@tauri-apps/cli-linux-arm64-musl` | `2.12.6` | transitive | `Apache-2.0 OR MIT` |
| `@tauri-apps/cli-linux-riscv64-gnu` | `2.12.6` | transitive | `Apache-2.0 OR MIT` |
| `@tauri-apps/cli-linux-x64-gnu` | `2.12.6` | transitive | `Apache-2.0 OR MIT` |
| `@tauri-apps/cli-linux-x64-musl` | `2.12.6` | transitive | `Apache-2.0 OR MIT` |
| `@tauri-apps/cli-win32-arm64-msvc` | `2.12.6` | transitive | `Apache-2.0 OR MIT` |
| `@tauri-apps/cli-win32-ia32-msvc` | `2.12.6` | transitive | `Apache-2.0 OR MIT` |
| `@tauri-apps/cli-win32-x64-msvc` | `2.12.6` | transitive | `Apache-2.0 OR MIT` |
| `@testing-library/dom` | `10.4.2` | transitive | `MIT` |
| `@testing-library/react` | `16.3.3` | direct-dev | `MIT` |
| `@tybys/wasm-util` | `0.10.3` | transitive | `MIT` |
| `@types/aria-query` | `5.0.4` | transitive | `MIT` |
| `@types/babel__core` | `7.20.5` | transitive | `MIT` |
| `@types/babel__generator` | `7.27.0` | transitive | `MIT` |
| `@types/babel__template` | `7.4.4` | transitive | `MIT` |
| `@types/babel__traverse` | `7.28.0` | transitive | `MIT` |
| `@types/chai` | `5.2.3` | transitive | `MIT` |
| `@types/deep-eql` | `4.0.2` | transitive | `MIT` |
| `@types/react-dom` | `19.3.0` | direct-dev | `MIT` |
| `@vitejs/plugin-react` | `4.7.0` | direct-dev | `MIT` |
| `@vitest/expect` | `3.2.7` | transitive | `MIT` |
| `@vitest/mocker` | `3.2.7` | transitive | `MIT` |
| `@vitest/pretty-format` | `3.2.7` | transitive | `MIT` |
| `@vitest/runner` | `3.2.7` | transitive | `MIT` |
| `@vitest/snapshot` | `3.2.7` | transitive | `MIT` |
| `@vitest/spy` | `3.2.7` | transitive | `MIT` |
| `@vitest/utils` | `3.2.7` | transitive | `MIT` |
| `agent-base` | `7.1.4` | transitive | `MIT` |
| `ansi-regex` | `5.0.1` | transitive | `MIT` |
| `ansi-styles` | `5.2.0` | transitive | `MIT` |
| `aria-query` | `5.3.0` | transitive | `Apache-2.0` |
| `assertion-error` | `2.0.1` | transitive | `MIT` |
| `baseline-browser-mapping` | `2.11.39` | transitive | `Apache-2.0` |
| `browserslist` | `4.29.6` | transitive | `MIT` |
| `cac` | `6.7.14` | transitive | `MIT` |
| `caniuse-lite` | `1.0.30001828` | transitive | `CC-BY-4.0` |
| `chai` | `5.3.3` | transitive | `MIT` |
| `check-error` | `2.1.3` | transitive | `MIT` |
| `convert-source-map` | `2.0.0` | transitive | `MIT` |
| `cssstyle` | `4.6.0` | transitive | `MIT` |
| `data-urls` | `5.0.0` | transitive | `MIT` |
| `decimal.js` | `10.6.0` | transitive | `MIT` |
| `deep-eql` | `5.0.2` | transitive | `MIT` |
| `detect-libc` | `2.1.2` | transitive | `Apache-2.0` |
| `dom-accessibility-api` | `0.5.16` | transitive | `MIT` |
| `electron-to-chromium` | `1.5.494` | transitive | `ISC` |
| `enhanced-resolve` | `5.27.0` | transitive | `MIT` |
| `entities` | `6.0.1` | transitive | `BSD-2-Clause` |
| `es-module-lexer` | `1.7.0` | transitive | `MIT` |
| `esbuild` | `0.25.12` | transitive | `MIT` |
| `escalade` | `3.2.0` | transitive | `MIT` |
| `estree-walker` | `3.0.3` | transitive | `MIT` |
| `expect-type` | `1.4.0` | transitive | `Apache-2.0` |
| `fdir` | `6.5.0` | transitive | `MIT` |
| `fsevents` | `2.3.3` | transitive | `MIT` |
| `gensync` | `1.0.0-beta.2` | transitive | `MIT` |
| `graceful-fs` | `4.2.12` | transitive | `BlueOak-1.0.0` |
| `html-encoding-sniffer` | `4.0.0` | transitive | `MIT` |
| `http-proxy-agent` | `7.0.2` | transitive | `MIT` |
| `https-proxy-agent` | `7.0.6` | transitive | `MIT` |
| `iconv-lite` | `0.6.3` | transitive | `MIT` |
| `is-potential-custom-element-name` | `1.0.1` | transitive | `MIT` |
| `jiti` | `2.7.0` | transitive | `MIT` |
| `js-tokens` | `4.0.0` | transitive | `MIT` |
| `js-tokens` | `9.0.1` | transitive | `MIT` |
| `jsdom` | `26.1.0` | direct-dev | `MIT` |
| `jsesc` | `3.1.0` | transitive | `MIT` |
| `json5` | `2.2.3` | transitive | `MIT` |
| `lightningcss` | `1.33.0` | transitive | `MPL-2.0` |
| `lightningcss-android-arm64` | `1.33.0` | transitive | `MPL-2.0` |
| `lightningcss-darwin-arm64` | `1.33.0` | transitive | `MPL-2.0` |
| `lightningcss-darwin-x64` | `1.33.0` | transitive | `MPL-2.0` |
| `lightningcss-freebsd-x64` | `1.33.0` | transitive | `MPL-2.0` |
| `lightningcss-linux-arm-gnueabihf` | `1.33.0` | transitive | `MPL-2.0` |
| `lightningcss-linux-arm64-gnu` | `1.33.0` | transitive | `MPL-2.0` |
| `lightningcss-linux-arm64-musl` | `1.33.0` | transitive | `MPL-2.0` |
| `lightningcss-linux-x64-gnu` | `1.33.0` | transitive | `MPL-2.0` |
| `lightningcss-linux-x64-musl` | `1.33.0` | transitive | `MPL-2.0` |
| `lightningcss-win32-arm64-msvc` | `1.33.0` | transitive | `MPL-2.0` |
| `lightningcss-win32-x64-msvc` | `1.33.0` | transitive | `MPL-2.0` |
| `loupe` | `3.2.1` | transitive | `MIT` |
| `lru-cache` | `10.4.3` | transitive | `ISC` |
| `lru-cache` | `5.1.1` | transitive | `ISC` |
| `lz-string` | `1.5.0` | transitive | `MIT` |
| `magic-string` | `0.30.21` | transitive | `MIT` |
| `magic-string` | `0.30.21` | transitive | `MIT` |
| `magic-string` | `0.30.21` | transitive | `MIT` |
| `magic-string` | `1.4.5` | transitive | `MIT` |
| `nanoid` | `3.3.20` | transitive | `MIT` |
| `node-releases` | `2.0.65` | transitive | `MIT` |
| `nwsapi` | `2.2.28` | transitive | `MIT` |
| `parse5` | `7.3.0` | transitive | `MIT` |
| `pathe` | `2.0.3` | transitive | `MIT` |
| `pathval` | `2.0.1` | transitive | `MIT` |
| `picocolors` | `1.1.1` | transitive | `ISC` |
| `picomatch` | `4.0.7` | transitive | `MIT` |
| `postcss` | `8.5.33` | transitive | `MIT` |
| `pretty-format` | `27.5.1` | transitive | `MIT` |
| `punycode` | `2.3.1` | transitive | `MIT` |
| `react-is` | `17.0.2` | transitive | `MIT` |
| `react-refresh` | `0.17.0` | transitive | `MIT` |
| `rollup` | `4.68.8` | transitive | `MIT` |
| `rrweb-cssom` | `0.8.0` | transitive | `MIT` |
| `safer-buffer` | `2.1.2` | transitive | `MIT` |
| `saxes` | `6.0.0` | transitive | `ISC` |
| `semver` | `6.3.2` | transitive | `ISC` |
| `siginfo` | `2.0.0` | transitive | `ISC` |
| `source-map-js` | `1.2.4` | transitive | `BSD-3-Clause` |
| `stackback` | `0.0.2` | transitive | `MIT` |
| `std-env` | `3.10.0` | transitive | `MIT` |
| `strip-literal` | `3.1.0` | transitive | `MIT` |
| `symbol-tree` | `3.2.4` | transitive | `MIT` |
| `tailwindcss` | `4.3.5` | direct-dev | `MIT` |
| `tapable` | `2.3.4` | transitive | `MIT` |
| `tinybench` | `2.9.0` | transitive | `MIT` |
| `tinyexec` | `0.3.2` | transitive | `MIT` |
| `tinyglobby` | `0.2.17` | transitive | `MIT` |
| `tinypool` | `1.1.1` | transitive | `MIT` |
| `tinyrainbow` | `2.0.0` | transitive | `MIT` |
| `tinyspy` | `4.0.6` | transitive | `MIT` |
| `tldts` | `6.1.86` | transitive | `MIT` |
| `tldts-core` | `6.1.86` | transitive | `MIT` |
| `tough-cookie` | `5.1.2` | transitive | `BSD-3-Clause` |
| `tr46` | `5.1.1` | transitive | `MIT` |
| `tslib` | `2.8.1` | transitive | `0BSD` |
| `typescript` | `5.9.3` | direct-dev | `Apache-2.0` |
| `update-browserslist-db` | `1.4.0` | transitive | `MIT` |
| `vite` | `6.4.6` | direct-dev | `MIT` |
| `vite-node` | `3.2.4` | transitive | `MIT` |
| `vitest` | `3.2.7` | direct-dev | `MIT` |
| `w3c-xmlserializer` | `5.0.0` | transitive | `MIT` |
| `webidl-conversions` | `7.0.0` | transitive | `BSD-2-Clause` |
| `whatwg-encoding` | `3.1.1` | transitive | `MIT` |
| `whatwg-mimetype` | `4.0.0` | transitive | `MIT` |
| `whatwg-url` | `14.2.0` | transitive | `MIT` |
| `why-is-node-running` | `2.3.0` | transitive | `MIT` |
| `ws` | `8.23.0` | transitive | `MIT` |
| `xml-name-validator` | `5.0.0` | transitive | `Apache-2.0` |
| `xmlchars` | `2.2.0` | transitive | `MIT` |
| `yallist` | `3.1.1` | transitive | `ISC` |

</details>

---

## 7. Standard License Texts Referenced by Bundled Components

The complete texts of licenses requiring reproduction with distributed binaries are included below (extracted directly from the installed packages in this repository's build environment).

<details>
<summary>Apache License, Version 2.0 (Apache-2.0)</summary>

```text
Apache License
                        Version 2.0, January 2004
                     https://www.apache.org/licenses/LICENSE-2.0

TERMS AND CONDITIONS FOR USE, REPRODUCTION, AND DISTRIBUTION

1. Definitions.

   "License" shall mean the terms and conditions for use, reproduction,
   and distribution as defined by Sections 1 through 9 of this document.

   "Licensor" shall mean the copyright owner or entity authorized by
   the copyright owner that is granting the License.

   "Legal Entity" shall mean the union of the acting entity and all
   other entities that control, are controlled by, or are under common
   control with that entity. For the purposes of this definition,
   "control" means (i) the power, direct or indirect, to cause the
   direction or management of such entity, whether by contract or
   otherwise, or (ii) ownership of fifty percent (50%) or more of the
   outstanding shares, or (iii) beneficial ownership of such entity.

   "You" (or "Your") shall mean an individual or Legal Entity
   exercising permissions granted by this License.

   "Source" form shall mean the preferred form for making modifications,
   including but not limited to software source code, documentation
   source, and configuration files.

   "Object" form shall mean any form resulting from mechanical
   transformation or translation of a Source form, including but
   not limited to compiled object code, generated documentation,
   and conversions to other media types.

   "Work" shall mean the work of authorship, whether in Source or
   Object form, made available under the License, as indicated by a
   copyright notice that is included in or attached to the work
   (an example is provided in the Appendix below).

   "Derivative Works" shall mean any work, whether in Source or Object
   form, that is based on (or derived from) the Work and for which the
   editorial revisions, annotations, elaborations, or other modifications
   represent, as a whole, an original work of authorship. For the purposes
   of this License, Derivative Works shall not include works that remain
   separable from, or merely link (or bind by name) to the interfaces of,
   the Work and Derivative Works thereof.

   "Contribution" shall mean any work of authorship, including
   the original version of the Work and any modifications or additions
   to that Work or Derivative Works thereof, that is intentionally
   submitted to Licensor for inclusion in the Work by the copyright owner
   or by an individual or Legal Entity authorized to submit on behalf of
   the copyright owner. For the purposes of this definition, "submitted"
   means any form of electronic, verbal, or written communication sent
   to the Licensor or its representatives, including but not limited to
   communication on electronic mailing lists, source code control systems,
   and issue tracking systems that are managed by, or on behalf of, the
   Licensor for the purpose of discussing and improving the Work, but
   excluding communication that is conspicuously marked or otherwise
   designated in writing by the copyright owner as "Not a Contribution."

   "Contributor" shall mean Licensor and any individual or Legal Entity
   on behalf of whom a Contribution has been received by Licensor and
   subsequently incorporated within the Work.

2. Grant of Copyright License. Subject to the terms and conditions of
   this License, each Contributor hereby grants to You a perpetual,
   worldwide, non-exclusive, no-charge, royalty-free, irrevocable
   copyright license to reproduce, prepare Derivative Works of,
   publicly display, publicly perform, sublicense, and distribute the
   Work and such Derivative Works in Source or Object form.

3. Grant of Patent License. Subject to the terms and conditions of
   this License, each Contributor hereby grants to You a perpetual,
   worldwide, non-exclusive, no-charge, royalty-free, irrevocable
   (except as stated in this section) patent license to make, have made,
   use, offer to sell, sell, import, and otherwise transfer the Work,
   where such license applies only to those patent claims licensable
   by such Contributor that are necessarily infringed by their
   Contribution(s) alone or by combination of their Contribution(s)
   with the Work to which such Contribution(s) was submitted. If You
   institute patent litigation against any entity (including a
   cross-claim or counterclaim in a lawsuit) alleging that the Work
   or a Contribution incorporated within the Work constitutes direct
   or contributory patent infringement, then any patent licenses
   granted to You under this License for that Work shall terminate
   as of the date such litigation is filed.

4. Redistribution. You may reproduce and distribute copies of the
   Work or Derivative Works thereof in any medium, with or without
   modifications, and in Source or Object form, provided that You
   meet the following conditions:

   (a) You must give any other recipients of the Work or
       Derivative Works a copy of this License; and

   (b) You must cause any modified files to carry prominent notices
       stating that You changed the files; and

   (c) You must retain, in the Source form of any Derivative Works
       that You distribute, all copyright, patent, trademark, and
       attribution notices from the Source form of the Work,
       excluding those notices that do not pertain to any part of
       the Derivative Works; and

   (d) If the Work includes a "NOTICE" text file as part of its
       distribution, then any Derivative Works that You distribute must
       include a readable copy of the attribution notices contained
       within such NOTICE file, excluding those notices that do not
       pertain to any part of the Derivative Works, in at least one
       of the following places: within a NOTICE text file distributed
       as part of the Derivative Works; within the Source form or
       documentation, if provided along with the Derivative Works; or,
       within a display generated by the Derivative Works, if and
       wherever such third-party notices normally appear. The contents
       of the NOTICE file are for informational purposes only and
       do not modify the License. You may add Your own attribution
       notices within Derivative Works that You distribute, alongside
       or as an addendum to the NOTICE text from the Work, provided
       that such additional attribution notices cannot be construed
       as modifying the License.

   You may add Your own copyright statement to Your modifications and
   may provide additional or different license terms and conditions
   for use, reproduction, or distribution of Your modifications, or
   for any such Derivative Works as a whole, provided Your use,
   reproduction, and distribution of the Work otherwise complies with
   the conditions stated in this License.

5. Submission of Contributions. Unless You explicitly state otherwise,
   any Contribution intentionally submitted for inclusion in the Work
   by You to the Licensor shall be under the terms and conditions of
   this License, without any additional terms or conditions.
   Notwithstanding the above, nothing herein shall supersede or modify
   the terms of any separate license agreement you may have executed
   with Licensor regarding such Contributions.

6. Trademarks. This License does not grant permission to use the trade
   names, trademarks, service marks, or product names of the Licensor,
   except as required for reasonable and customary use in describing the
   origin of the Work and reproducing the content of the NOTICE file.

7. Disclaimer of Warranty. Unless required by applicable law or
   agreed to in writing, Licensor provides the Work (and each
   Contributor provides its Contributions) on an "AS IS" BASIS,
   WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or
   implied, including, without limitation, any warranties or conditions
   of TITLE, NON-INFRINGEMENT, MERCHANTABILITY, or FITNESS FOR A
   PARTICULAR PURPOSE. You are solely responsible for determining the
   appropriateness of using or redistributing the Work and assume any
   risks associated with Your exercise of permissions under this License.

8. Limitation of Liability. In no event and under no legal theory,
   whether in tort (including negligence), contract, or otherwise,
   unless required by applicable law (such as deliberate and grossly
   negligent acts) or agreed to in writing, shall any Contributor be
   liable to You for damages, including any direct, indirect, special,
   incidental, or consequential damages of any character arising as a
   result of this License or out of the use or inability to use the
   Work (including but not limited to damages for loss of goodwill,
   work stoppage, computer failure or malfunction, or any and all
   other commercial damages or losses), even if such Contributor
   has been advised of the possibility of such damages.

9. Accepting Warranty or Additional Liability. While redistributing
   the Work or Derivative Works thereof, You may choose to offer,
   and charge a fee for, acceptance of support, warranty, indemnity,
   or other liability obligations and/or rights consistent with this
   License. However, in accepting such obligations, You may act only
   on Your own behalf and on Your sole responsibility, not on behalf
   of any other Contributor, and only if You agree to indemnify,
   defend, and hold each Contributor harmless for any liability
   incurred by, or claims asserted against, such Contributor by reason
   of your accepting any such warranty or additional liability.

END OF TERMS AND CONDITIONS

APPENDIX: How to apply the Apache License to your work.

   To apply the Apache License to your work, attach the following
   boilerplate notice, with the fields enclosed by brackets "[]"
   replaced with your own identifying information. (Don't include
   the brackets!)  The text should be enclosed in the appropriate
   comment syntax for the file format. We also recommend that a
   file or class name and description of purpose be included on the
   same "printed page" as the copyright notice for easier
   identification within third-party archives.

Copyright [yyyy] [name of copyright owner]

Licensed under the Apache License, Version 2.0 (the "License");
you may not use this file except in compliance with the License.
You may obtain a copy of the License at

	https://www.apache.org/licenses/LICENSE-2.0

Unless required by applicable law or agreed to in writing, software
distributed under the License is distributed on an "AS IS" BASIS,
WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
See the License for the specific language governing permissions and
limitations under the License.
```
</details>

<details>
<summary>Mozilla Public License, Version 2.0 (MPL-2.0)</summary>

```text
Mozilla Public License Version 2.0
==================================

1. Definitions
--------------

1.1. "Contributor"
    means each individual or legal entity that creates, contributes to
    the creation of, or owns Covered Software.

1.2. "Contributor Version"
    means the combination of the Contributions of others (if any) used
    by a Contributor and that particular Contributor's Contribution.

1.3. "Contribution"
    means Covered Software of a particular Contributor.

1.4. "Covered Software"
    means Source Code Form to which the initial Contributor has attached
    the notice in Exhibit A, the Executable Form of such Source Code
    Form, and Modifications of such Source Code Form, in each case
    including portions thereof.

1.5. "Incompatible With Secondary Licenses"
    means

    (a) that the initial Contributor has attached the notice described
        in Exhibit B to the Covered Software; or

    (b) that the Covered Software was made available under the terms of
        version 1.1 or earlier of the License, but not also under the
        terms of a Secondary License.

1.6. "Executable Form"
    means any form of the work other than Source Code Form.

1.7. "Larger Work"
    means a work that combines Covered Software with other material, in 
    a separate file or files, that is not Covered Software.

1.8. "License"
    means this document.

1.9. "Licensable"
    means having the right to grant, to the maximum extent possible,
    whether at the time of the initial grant or subsequently, any and
    all of the rights conveyed by this License.

1.10. "Modifications"
    means any of the following:

    (a) any file in Source Code Form that results from an addition to,
        deletion from, or modification of the contents of Covered
        Software; or

    (b) any new file in Source Code Form that contains any Covered
        Software.

1.11. "Patent Claims" of a Contributor
    means any patent claim(s), including without limitation, method,
    process, and apparatus claims, in any patent Licensable by such
    Contributor that would be infringed, but for the grant of the
    License, by the making, using, selling, offering for sale, having
    made, import, or transfer of either its Contributions or its
    Contributor Version.

1.12. "Secondary License"
    means either the GNU General Public License, Version 2.0, the GNU
    Lesser General Public License, Version 2.1, the GNU Affero General
    Public License, Version 3.0, or any later versions of those
    licenses.

1.13. "Source Code Form"
    means the form of the work preferred for making modifications.

1.14. "You" (or "Your")
    means an individual or a legal entity exercising rights under this
    License. For legal entities, "You" includes any entity that
    controls, is controlled by, or is under common control with You. For
    purposes of this definition, "control" means (a) the power, direct
    or indirect, to cause the direction or management of such entity,
    whether by contract or otherwise, or (b) ownership of more than
    fifty percent (50%) of the outstanding shares or beneficial
    ownership of such entity.

2. License Grants and Conditions
--------------------------------

2.1. Grants

Each Contributor hereby grants You a world-wide, royalty-free,
non-exclusive license:

(a) under intellectual property rights (other than patent or trademark)
    Licensable by such Contributor to use, reproduce, make available,
    modify, display, perform, distribute, and otherwise exploit its
    Contributions, either on an unmodified basis, with Modifications, or
    as part of a Larger Work; and

(b) under Patent Claims of such Contributor to make, use, sell, offer
    for sale, have made, import, and otherwise transfer either its
    Contributions or its Contributor Version.

2.2. Effective Date

The licenses granted in Section 2.1 with respect to any Contribution
become effective for each Contribution on the date the Contributor first
distributes such Contribution.

2.3. Limitations on Grant Scope

The licenses granted in this Section 2 are the only rights granted under
this License. No additional rights or licenses will be implied from the
distribution or licensing of Covered Software under this License.
Notwithstanding Section 2.1(b) above, no patent license is granted by a
Contributor:

(a) for any code that a Contributor has removed from Covered Software;
    or

(b) for infringements caused by: (i) Your and any other third party's
    modifications of Covered Software, or (ii) the combination of its
    Contributions with other software (except as part of its Contributor
    Version); or

(c) under Patent Claims infringed by Covered Software in the absence of
    its Contributions.

This License does not grant any rights in the trademarks, service marks,
or logos of any Contributor (except as may be necessary to comply with
the notice requirements in Section 3.4).

2.4. Subsequent Licenses

No Contributor makes additional grants as a result of Your choice to
distribute the Covered Software under a subsequent version of this
License (see Section 10.2) or under the terms of a Secondary License (if
permitted under the terms of Section 3.3).

2.5. Representation

Each Contributor represents that the Contributor believes its
Contributions are its original creation(s) or it has sufficient rights
to grant the rights to its Contributions conveyed by this License.

2.6. Fair Use

This License is not intended to limit any rights You have under
applicable copyright doctrines of fair use, fair dealing, or other
equivalents.

2.7. Conditions

Sections 3.1, 3.2, 3.3, and 3.4 are conditions of the licenses granted
in Section 2.1.

3. Responsibilities
-------------------

3.1. Distribution of Source Form

All distribution of Covered Software in Source Code Form, including any
Modifications that You create or to which You contribute, must be under
the terms of this License. You must inform recipients that the Source
Code Form of the Covered Software is governed by the terms of this
License, and how they can obtain a copy of this License. You may not
attempt to alter or restrict the recipients' rights in the Source Code
Form.

3.2. Distribution of Executable Form

If You distribute Covered Software in Executable Form then:

(a) such Covered Software must also be made available in Source Code
    Form, as described in Section 3.1, and You must inform recipients of
    the Executable Form how they can obtain a copy of such Source Code
    Form by reasonable means in a timely manner, at a charge no more
    than the cost of distribution to the recipient; and

(b) You may distribute such Executable Form under the terms of this
    License, or sublicense it under different terms, provided that the
    license for the Executable Form does not attempt to limit or alter
    the recipients' rights in the Source Code Form under this License.

3.3. Distribution of a Larger Work

You may create and distribute a Larger Work under terms of Your choice,
provided that You also comply with the requirements of this License for
the Covered Software. If the Larger Work is a combination of Covered
Software with a work governed by one or more Secondary Licenses, and the
Covered Software is not Incompatible With Secondary Licenses, this
License permits You to additionally distribute such Covered Software
under the terms of such Secondary License(s), so that the recipient of
the Larger Work may, at their option, further distribute the Covered
Software under the terms of either this License or such Secondary
License(s).

3.4. Notices

You may not remove or alter the substance of any license notices
(including copyright notices, patent notices, disclaimers of warranty,
or limitations of liability) contained within the Source Code Form of
the Covered Software, except that You may alter any license notices to
the extent required to remedy known factual inaccuracies.

3.5. Application of Additional Terms

You may choose to offer, and to charge a fee for, warranty, support,
indemnity or liability obligations to one or more recipients of Covered
Software. However, You may do so only on Your own behalf, and not on
behalf of any Contributor. You must make it absolutely clear that any
such warranty, support, indemnity, or liability obligation is offered by
You alone, and You hereby agree to indemnify every Contributor for any
liability incurred by such Contributor as a result of warranty, support,
indemnity or liability terms You offer. You may include additional
disclaimers of warranty and limitations of liability specific to any
jurisdiction.

4. Inability to Comply Due to Statute or Regulation
---------------------------------------------------

If it is impossible for You to comply with any of the terms of this
License with respect to some or all of the Covered Software due to
statute, judicial order, or regulation then You must: (a) comply with
the terms of this License to the maximum extent possible; and (b)
describe the limitations and the code they affect. Such description must
be placed in a text file included with all distributions of the Covered
Software under this License. Except to the extent prohibited by statute
or regulation, such description must be sufficiently detailed for a
recipient of ordinary skill to be able to understand it.

5. Termination
--------------

5.1. The rights granted under this License will terminate automatically
if You fail to comply with any of its terms. However, if You become
compliant, then the rights granted under this License from a particular
Contributor are reinstated (a) provisionally, unless and until such
Contributor explicitly and finally terminates Your grants, and (b) on an
ongoing basis, if such Contributor fails to notify You of the
non-compliance by some reasonable means prior to 60 days after You have
come back into compliance. Moreover, Your grants from a particular
Contributor are reinstated on an ongoing basis if such Contributor
notifies You of the non-compliance by some reasonable means, this is the
first time You have received notice of non-compliance with this License
from such Contributor, and You become compliant prior to 30 days after
Your receipt of the notice.

5.2. If You initiate litigation against any entity by asserting a patent
infringement claim (excluding declaratory judgment actions,
counter-claims, and cross-claims) alleging that a Contributor Version
directly or indirectly infringes any patent, then the rights granted to
You by any and all Contributors for the Covered Software under Section
2.1 of this License shall terminate.

5.3. In the event of termination under Sections 5.1 or 5.2 above, all
end user license agreements (excluding distributors and resellers) which
have been validly granted by You or Your distributors under this License
prior to termination shall survive termination.

************************************************************************
*                                                                      *
*  6. Disclaimer of Warranty                                           *
*  -------------------------                                           *
*                                                                      *
*  Covered Software is provided under this License on an "as is"       *
*  basis, without warranty of any kind, either expressed, implied, or  *
*  statutory, including, without limitation, warranties that the       *
*  Covered Software is free of defects, merchantable, fit for a        *
*  particular purpose or non-infringing. The entire risk as to the     *
*  quality and performance of the Covered Software is with You.        *
*  Should any Covered Software prove defective in any respect, You     *
*  (not any Contributor) assume the cost of any necessary servicing,   *
*  repair, or correction. This disclaimer of warranty constitutes an   *
*  essential part of this License. No use of any Covered Software is   *
*  authorized under this License except under this disclaimer.         *
*                                                                      *
************************************************************************

************************************************************************
*                                                                      *
*  7. Limitation of Liability                                          *
*  --------------------------                                          *
*                                                                      *
*  Under no circumstances and under no legal theory, whether tort      *
*  (including negligence), contract, or otherwise, shall any           *
*  Contributor, or anyone who distributes Covered Software as          *
*  permitted above, be liable to You for any direct, indirect,         *
*  special, incidental, or consequential damages of any character      *
*  including, without limitation, damages for lost profits, loss of    *
*  goodwill, work stoppage, computer failure or malfunction, or any    *
*  and all other commercial damages or losses, even if such party      *
*  shall have been informed of the possibility of such damages. This   *
*  limitation of liability shall not apply to liability for death or   *
*  personal injury resulting from such party's negligence to the       *
*  extent applicable law prohibits such limitation. Some               *
*  jurisdictions do not allow the exclusion or limitation of           *
*  incidental or consequential damages, so this exclusion and          *
*  limitation may not apply to You.                                    *
*                                                                      *
************************************************************************

8. Litigation
-------------

Any litigation relating to this License may be brought only in the
courts of a jurisdiction where the defendant maintains its principal
place of business and such litigation shall be governed by laws of that
jurisdiction, without reference to its conflict-of-law provisions.
Nothing in this Section shall prevent a party's ability to bring
cross-claims or counter-claims.

9. Miscellaneous
----------------

This License represents the complete agreement concerning the subject
matter hereof. If any provision of this License is held to be
unenforceable, such provision shall be reformed only to the extent
necessary to make it enforceable. Any law or regulation which provides
that the language of a contract shall be construed against the drafter
shall not be used to construe this License against a Contributor.

10. Versions of the License
---------------------------

10.1. New Versions

Mozilla Foundation is the license steward. Except as provided in Section
10.3, no one other than the license steward has the right to modify or
publish new versions of this License. Each version will be given a
distinguishing version number.

10.2. Effect of New Versions

You may distribute the Covered Software under the terms of the version
of the License under which You originally received the Covered Software,
or under the terms of any subsequent version published by the license
steward.

10.3. Modified Versions

If you create software not governed by this License, and you want to
create a new license for such software, you may create and use a
modified version of this License if you rename the license and remove
any references to the name of the license steward (except to note that
such modified license differs from this License).

10.4. Distributing Source Code Form that is Incompatible With Secondary
Licenses

If You choose to distribute Source Code Form that is Incompatible With
Secondary Licenses under the terms of this version of the License, the
notice described in Exhibit B of this License must be attached.

Exhibit A - Source Code Form License Notice
-------------------------------------------

  This Source Code Form is subject to the terms of the Mozilla Public
  License, v. 2.0. If a copy of the MPL was not distributed with this
  file, You can obtain one at http://mozilla.org/MPL/2.0/.

If it is not possible or desirable to put the notice in a particular
file, then You may include the notice in a location (such as a LICENSE
file in a relevant directory) where a recipient would be likely to look
for such a notice.

You may add additional accurate notices of copyright ownership.

Exhibit B - "Incompatible With Secondary Licenses" Notice
---------------------------------------------------------

  This Source Code Form is "Incompatible With Secondary Licenses", as
  defined by the Mozilla Public License, v. 2.0.
```
</details>

<details>
<summary>BSD 2-Clause License (BSD-2-Clause)</summary>

```text
Copyright (c) Felix Böhm
All rights reserved.

Redistribution and use in source and binary forms, with or without modification, are permitted provided that the following conditions are met:

Redistributions of source code must retain the above copyright notice, this list of conditions and the following disclaimer.

Redistributions in binary form must reproduce the above copyright notice, this list of conditions and the following disclaimer in the documentation and/or other materials provided with the distribution.

THIS IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS,
EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
```
</details>

<details>
<summary>BSD 3-Clause License (BSD-3-Clause)</summary>

```text
Copyright (c) 2016 Dropbox, Inc.
All rights reserved.

Redistribution and use in source and binary forms, with or without modification, are permitted provided that the following conditions are met:

1. Redistributions of source code must retain the above copyright notice, this list of conditions and the following disclaimer.

2. Redistributions in binary form must reproduce the above copyright notice, this list of conditions and the following disclaimer in the documentation and/or other materials provided with the distribution.

3. Neither the name of the copyright holder nor the names of its contributors may be used to endorse or promote products derived from this software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
```
</details>

<details>
<summary>zlib License (Zlib)</summary>

```text
Copyright (c) 2024 Orson Peters

This software is provided 'as-is', without any express or implied warranty. In
no event will the authors be held liable for any damages arising from the use of
this software.

Permission is granted to anyone to use this software for any purpose, including
commercial applications, and to alter it and redistribute it freely, subject to
the following restrictions:

1. The origin of this software must not be misrepresented; you must not claim
    that you wrote the original software. If you use this software in a product,
    an acknowledgment in the product documentation would be appreciated but is
    not required.

2. Altered source versions must be plainly marked as such, and must not be
    misrepresented as being the original software.

3. This notice may not be removed or altered from any source distribution.
```
</details>

### Canonical SPDX License References
- **MIT License:** <https://spdx.org/licenses/MIT.html> (see also [`LICENSE`](./LICENSE))
- **Apache License 2.0:** <https://spdx.org/licenses/Apache-2.0.html>
- **Apache-2.0 WITH LLVM-exception:** <https://spdx.org/licenses/LLVM-exception.html>
- **Mozilla Public License 2.0:** <https://spdx.org/licenses/MPL-2.0.html>
- **ISC License:** <https://spdx.org/licenses/ISC.html>
- **BSD 2-Clause / 3-Clause:** <https://spdx.org/licenses/BSD-2-Clause.html>, <https://spdx.org/licenses/BSD-3-Clause.html>
- **Unicode License v3:** <https://spdx.org/licenses/Unicode-3.0.html>
- **zlib License:** <https://spdx.org/licenses/Zlib.html>
- **SIL Open Font License 1.1 (KaTeX Fonts):** <https://spdx.org/licenses/OFL-1.1.html>
- **Community Data License Agreement — Permissive 2.0:** <https://spdx.org/licenses/CDLA-Permissive-2.0.html>
- **Creative Commons Attribution 4.0 (dev-only `caniuse-lite`):** <https://spdx.org/licenses/CC-BY-4.0.html>
- **Blue Oak Model License 1.0.0 (dev-only `graceful-fs`):** <https://spdx.org/licenses/BlueOak-1.0.0.html>
- **0BSD / MIT-0 / Unlicense / CC0-1.0:** <https://spdx.org/licenses/0BSD.html>, <https://spdx.org/licenses/MIT-0.html>, <https://spdx.org/licenses/Unlicense.html>, <https://spdx.org/licenses/CC0-1.0.html>

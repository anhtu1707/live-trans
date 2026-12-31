# License and distribution notes

This repository contains original application code for Live Trans. It integrates or depends on third-party components with their own licenses. This document is a practical summary, not legal advice. Review upstream license texts before distributing binaries.

## Live Trans application code

Original source code in this repository is provided under the MIT License. See the root `LICENSE` file.

## TinyASR

- Upstream: `https://github.com/dkaraush/tinyasr` (Telegram TinyASR).
- Code license: Apache License 2.0.
- Model files in the upstream `models/` directory: Apache License 2.0 according to the upstream README.
- Training data attribution: models were trained primarily on YODAS v3 (ESPnet, CC BY 3.0), a corpus of Creative Commons-licensed YouTube audio; unknown or additional per-source attribution requirements should be checked in the upstream dataset card.
- Voice activity detection: Silero VAD (MIT).

Live Trans does not bundle TinyASR by default. Users install the shared library and model files separately. If you distribute an installer that includes TinyASR binaries or models, include the Apache 2.0 license text, preserve notices, and include the YODAS v3 attribution.

## VieNeu-TTS-Rust

- Upstream: `https://github.com/vuisme/VieNeu-TTS-Rust`.
- License: Apache License 2.0.
- Models and derived components referenced upstream include VieNeu-TTS models, sea-g2p, MOSS Audio Tokenizer, Candle, and ONNX Runtime, each with its own upstream terms and model licenses.

Live Trans does not bundle VieNeu-TTS-Rust or its models by default. When distributing a package that includes the VieNeu binary, model weights, or runtime libraries, include the upstream Apache 2.0 license, third-party notices, and model license terms. Check whether the selected model (for example `enhanced` or cloned voices) has additional gating or usage restrictions.

## Capture backend

- `capture-system-or-process-audio` and its platform backend crates: dual licensed MIT OR Apache-2.0.
- The Windows backend uses WASAPI process loopback APIs; the Linux backend dynamically loads PipeWire and PulseAudio client libraries. Those system libraries are not redistributed; users install them with their operating system.

## Desktop and frontend frameworks

- Tauri, tauri plugins, Wry, Tao: MIT or Apache-2.0.
- React and React DOM: MIT.
- Lucide icons: ISC.
- esbuild, TypeScript, tsx, and development tools: their respective MIT/Apache-2.0 licenses.
- rodio, cpal, reqwest, tokio, serde, and other Rust crates: licenses are listed in `Cargo.lock` metadata and their crate manifests.

## Exported content

Transcript exports are generated locally from user audio. Users are responsible for complying with recording consent, privacy, and copyright rules applicable to captured audio, transcription, translation provider terms, and synthesized voice output.

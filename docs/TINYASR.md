# TinyASR integration

Live Trans integrates TinyASR from `https://github.com/dkaraush/tinyasr` (published as Telegram TinyASR). The upstream project provides the model files on Hugging Face under the `TelegramMessenger/TinyASR` organization.

## API contract

The Rust backend loads the shared library dynamically with `libloading` and calls the version 10 C API declared in upstream `include/tinyasr.h`:

- `tinyasr_version`
- `tinyasr_load_file`
- `tinyasr_free`
- `tinyasr_chunk_ms`
- `tinyasr_set_threads`
- `tinyasr_lang_count`
- `tinyasr_lang`
- `tinyasr_session_new`
- `tinyasr_session_push`
- `tinyasr_session_finish`
- `tinyasr_session_set_context`
- `tinyasr_session_free`

If the loaded library reports an API version below 10, startup fails with an explicit message asking for a rebuild from the current upstream source.

## Library discovery order

1. The path configured in Settings > Speech (`stt.libraryPath`). A direct file path or a directory containing the library file is accepted.
2. The `LIVE_TRANS_TINYASR_LIB` environment variable.
3. The application data directory under `native/`.
4. The application resource directory under `native/` and its root.
5. The executable directory and its `native/` subdirectory.
6. A relative `native/` directory in the working directory.

Expected file names: `tinyasr.dll` or `libtinyasr.dll` on Windows, `libtinyasr.so` or `tinyasr.so` on Linux, `libtinyasr.dylib` or `tinyasr.dylib` on macOS.

## Model files

Two files are required:

- Recognizer model: a `.tzf` file such as `vi.tzf` or a multilingual model such as `en-ru-uk.tzf` or `en-es-it-pt.tzf`.
- VAD model: `silero_vad.onnx`.

Paths are auto-detected by default. The application searches the app data `models/` folder, bundled application resources, the folder next to the executable, the working directory, and a `models/` subfolder in each of those locations. The full Windows package bundles all 38 TinyASR recognizer model files, so every supported source language is available offline; English resolves to `en-ru-uk.tzf`, Japanese to `ja.tzf`, Vietnamese to `vi.tzf`, and Silero VAD resolves to `silero_vad.onnx`. Settings > Speech paths are optional explicit overrides: leave them empty for auto-detection, or use the file picker to force a specific file. The upstream repository distributes these files gzip-compressed; decompress them before use.

Each recognizer model supports one or more languages. The requested source language must be present in the loaded model. When TinyASR rejects a language, the error message lists all model languages so the user can select the correct language or model.

## Session behavior

- One TinyASR session recognizes exactly one language.
- Changing the source language in the running UI stops the pipeline and starts a new session with a clean TinyASR session.
- The application feeds 16 kHz mono float32 audio in chunks sized from `tinyasr_chunk_ms` (at least 40 ms, with a minimum internal chunk of 1024 samples).
- `partial` events update the draft row and may trigger a debounced preview translation.
- `commit` events create final transcript segments with source text, start and end timestamps, and word metadata. Final translation starts immediately.
- `eou` events are forwarded as turn boundaries.
- On stop, the remaining buffered audio is pushed to the session, `tinyasr_session_finish` flushes final events, and the draft is cleared.
- On startup, `tinyasr_set_threads` is called when the configured thread count is greater than one.
- Optional context biasing is applied with `tinyasr_session_set_context` using the text in Settings > Speech > Context or jargon hints.

The append-only commit semantics are handled by the transcript store: every commit creates a new segment, partial state stays separate, and stale translation revisions are ignored.

## Model and language notes

The upstream model table includes English, Vietnamese, Chinese, Japanese, Korean, French, German, Spanish, Russian, Thai, Indonesian, and many more languages. Some models bundle several languages. Common model file mappings used by `scripts/setup-models.ps1`:

| Languages | Model file |
| --- | --- |
| en, ru, uk | `en-ru-uk.tzf` |
| vi | `vi.tzf` |
| zh | `zh.tzf` |
| ja | `ja.tzf` |
| ko | `ko.tzf` |
| fr, de | `fr-de.tzf` |
| es, it, pt | `en-es-it-pt.tzf` |
| hi, mr, ur | `hi-mr-ur.tzf` |
| ta, te, kn, ml | `ta-te-kn-ml.tzf` |
| tr, az | `tr-az.tzf` |
| th, lo | `th-lo.tzf` |
| id, ms | `id-ms.tzf` |

Download the model that contains your source language rather than loading all models at once.

The source language selector includes common languages. TinyASR does not auto-detect language during a live session because it requires one language per session. The application keeps the original language and does not rewrite the source transcript.

## CPU and latency controls

- Beam width affects full-context re-decodes. Values 1 and 2 reduce CPU use; the default is 4.
- Low CPU mode sets TinyASR's `low_cpu` session option.
- Worker threads are passed to `tinyasr_set_threads`. A value of 1 keeps inference on the STT worker thread.
- The noise gate in Settings > Audio is an additional pre-STT energy gate. TinyASR's built-in Silero VAD remains active for end-of-turn detection.

## Failure handling

Missing library or model paths fail before audio capture starts and return a clear error that contains the checked path and an instruction to update Settings > Speech. If the model or library is corrupted, the upstream loader error text is preserved in the displayed message. If recognition fails during a session, the session stops with an error status and a toast notification instead of leaving a stale running state.

## License

TinyASR and its model files are licensed under Apache License 2.0. Models were trained primarily on YODAS v3 (CC BY 3.0). Voice activity detection uses Silero VAD (MIT). See [LICENSE_NOTES.md](LICENSE_NOTES.md).

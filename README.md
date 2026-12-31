# Live Trans

Live Trans is a desktop application for realtime speech and system audio transcription and translation. It is built with Rust, Tauri 2, and React with TypeScript. TinyASR runs offline on CPU, translation supports multiple remote and local providers with automatic model discovery, and VieNeu-TTS-Rust is integrated for local Vietnamese speech synthesis.

## Features

- Audio capture from physical or virtual microphones, a selected application's audio process tree, or system audio loopback. Per-application capture requires Windows 11 build 20348 or newer; older Windows 10 builds automatically use system audio with an explicit notice.
- Windows per-application capture through the WASAPI Process Loopback API with process-tree inclusion and system audio fallback.
- Linux capture through PipeWire or PulseAudio stream routing and monitor sources, with a clear error or system fallback when a target is unavailable.
- Microphone capture through cpal. Audio is downmixed to mono, resampled to 16 kHz float32, metered, noise-gated, and buffered without blocking the audio callback.
- Offline streaming speech recognition with TinyASR: draft partial text, finalized commit segments with word timestamps, end-of-turn events, session rotation on language change, and context biasing.
- Multi-provider translation with streaming output: OpenAI-compatible endpoints (OpenAI, DeepSeek, OpenRouter, Ollama, LM Studio, vLLM, custom base URL), Anthropic, Google Gemini, and LibreTranslate for local offline translation.
- Automatic model fetching with a `/models` request, five-minute cache, manual refresh, search, per-provider selected model persistence, connection ping, and latency display.
- Debounced partial translation previews and immediate final translation. Stale partial requests are cancelled and final jobs run in FIFO order with retry backoff.
- Parallel source transcript and translated output with draft and final states, per-segment latency, copy, speak again, pin, clear, and TXT/SRT/JSON export.
- Frameless, transparent, always-on-top overlay window with drag, lock, click-through, line count, font size, background opacity, width, and bilingual or single-language modes.
- Local Vietnamese TTS through VieNeu-TTS-Rust, with automatic server startup, FIFO queue and drop-old or replace-latest backpressure policies, and fallback to an OpenAI-compatible TTS endpoint or the system speech engine.
- Feedback guard that mutes capture while TTS is speaking, plus a warning state when it is disabled.
- Status bar with CPU, RAM, input meter, STT and translation latency, TTS queue state, dropped audio samples, and elapsed session time.
- Dark precision-studio theme by default, compact light theme, vector-only icons, and no emoji in the interface or documentation.

## Quick start

1. Install dependencies and build the frontend:

   ```powershell
   npm install
   npm run build
   ```

2. Prepare TinyASR and its models. See [docs/TINYASR.md](docs/TINYASR.md) and the helper scripts:

   ```powershell
   powershell -ExecutionPolicy Bypass -File scripts/setup-tinyasr.ps1
   powershell -ExecutionPolicy Bypass -File scripts/setup-models.ps1 -Languages en,vi
   ```

3. Optional: install VieNeu-TTS-Rust for local Vietnamese TTS. See [docs/TTS.md](docs/TTS.md):

   ```powershell
   powershell -ExecutionPolicy Bypass -File scripts/setup-vieneu.ps1
   ```

4. Run the desktop application in development:

   ```powershell
   npm run dev
   ```

5. Build installers and binaries:

   ```powershell
   npm run tauri build
   ```

   Build prerequisites for Windows and Linux are documented in [docs/BUILD.md](docs/BUILD.md).

## Translation providers

| Provider | Adapter | Model discovery | Notes |
| --- | --- | --- | --- |
| OpenAI | OpenAI-compatible | GET /models | API key required |
| DeepSeek | OpenAI-compatible | GET /models | API key required |
| OpenRouter | OpenAI-compatible | GET /models | API key required |
| Ollama | OpenAI-compatible | GET /models | Local server, no key by default |
| LM Studio | OpenAI-compatible | GET /models | Local server |
| vLLM | OpenAI-compatible | GET /models | Local server |
| Custom | OpenAI-compatible | GET /models | Any compatible base URL |
| Anthropic | Anthropic Messages | GET /v1/models | Streaming text deltas |
| Google Gemini | Gemini generateContent | GET /v1beta/models | Streaming SSE |
| Local offline | LibreTranslate | Fixed local model | POST /translate and GET /languages |

All provider base URLs and API keys are stored per provider in the local application config file. Models are selected independently for each provider.

## Global shortcuts

| Shortcut | Action |
| --- | --- |
| Ctrl+Alt+Shift+O | Show or hide the overlay |
| Ctrl+Alt+Shift+C | Toggle overlay click-through |

## Project structure

```text
src-tauri/                 Tauri desktop shell and Rust backend
  src/audio/               Mic capture, application/system loopback, resampler, meter, ducking
  src/stt/                 TinyASR dynamic FFI, event parser, STT worker
  src/mt/                  Provider adapters, model fetcher/cache, SSE parser, translation scheduler
  src/tts/                 VieNeu integration, TTS queue, playback thread, fallbacks
  src/overlay/             Overlay window creation, sizing, click-through, visibility
  src/commands.rs          Tauri command surface
  src/state.rs             Session orchestration, transcript store integration, settings
  src/export.rs            TXT, SRT, JSON formatters
src/                       React frontend
  components/              Top bar, audio picker, provider selector, transcript stream, overlay, inspector
  hooks/                   Live session controller and event batching
  services/                Tauri API wrappers, pure utilities, transcript reducer
  styles/                  Design tokens and application styles
docs/                      Build, TinyASR, TTS, architecture, and license notes
scripts/                   Setup helpers and deterministic frontend build
tests/                     Frontend unit tests
```

## Full packaged build

The full Windows package includes TinyASR, all 38 recognizer model files covering every supported source language, Silero VAD, VieNeu-TTS-Rust, its q8 model, and its runtime DLLs. Release artifacts are placed under `release/`:

- `LiveTrans-0.1.0-win64-setup.exe` - NSIS installer with all resources
- `LiveTrans-0.1.0-win64-full.zip` - portable folder with the executable and bundled runtime folders

Runtime paths are auto-detected relative to the installed executable and resource directory, so no path setup is needed after installation. See [docs/BUILD.md](docs/BUILD.md) for the staging layout and rebuild steps.
## Tests

```powershell
npm run test:frontend
npm run test:rust
npm run check
```

Rust tests cover the streaming resampler, TinyASR event parsing and worker dispatch, provider model fetching and caching with mock HTTP servers, SSE parsing, translation scheduling and worker ordering, TTS queue policies, transcript revisions, settings sanitization, and export formatters. Frontend tests cover the transcript reducer, provider model search and status logic, and formatting helpers.

## Documentation

- [Build and packaging](docs/BUILD.md)
- [TinyASR integration and checkpoints](docs/TINYASR.md)
- [VieNeu-TTS-Rust integration](docs/TTS.md)
- [Architecture and concurrency](docs/ARCHITECTURE.md)
- [License and distribution notes](docs/LICENSE_NOTES.md)

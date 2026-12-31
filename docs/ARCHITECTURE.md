# Architecture and concurrency

## Pipeline overview

```text
Audio source
  microphone (cpal) or application/system loopback
        |
        v
AudioProcessor
  downmix mono -> resample 16 kHz float32 -> gain -> noise gate -> meter -> feedback guard
        |
        v
AudioChannel bounded ring buffer (30 seconds of 16 kHz samples)
        |
        v
STT worker thread (TinyASR session)
  partial -> draft row (optional debounced preview translation)
  commit  -> final segment -> translation queue
  eou     -> turn boundary
        |
        v
Translation worker
  final queue (FIFO, retries) and debounced partial slot with cancellation
  provider adapter: OpenAI-compatible, Anthropic, Gemini, LibreTranslate
        |
        +--> TranscriptStore + event emitter (UI and overlay)
        |
        +--> TTS worker (when enabled and session is running)
                queue policy -> synthesis -> playback thread (rodio)
```

The audio callback never blocks on inference, translation, or disk access. It pushes samples into a bounded queue; if the consumer falls behind, the oldest samples are discarded and the dropped count is reported in the status bar. Partial projection updates are emitted at most every 60 ms per STT worker, and the frontend batches all transcript events into a single animation-frame flush.

## Audio capture

- Microphone: cpal input stream. The callback downmixes channels, resamples with a streaming linear interpolator plus a one-pole anti-alias filter, applies gain and an energy gate, updates RMS and peak meters, applies the ducking gain, and pushes to the audio channel.
- Application and system loopback: uses `capture-system-or-process-audio`, which implements WASAPI Process Loopback with process-tree scope on Windows and runtime-loaded PipeWire/PulseAudio capture on Linux. The manager converts audio to 16 kHz mono PCM; the backend converts samples to float32 and runs the same processor chain.
- Application capture requests the target process tree (`ProcessScope::Tree`). If the target cannot be opened and system fallback is enabled, the pipeline falls back to default output capture and emits a warning toast and session warning.
- Capture errors trigger a fatal session handler that stops the pipeline cleanly, clears channel state, sets an error status, and shows a toast.

## STT worker

A dedicated OS thread owns the TinyASR session. It polls the audio channel, accumulates chunk-sized blocks, and calls `tinyasr_session_push`. Event parsing is defensive: unknown event types are ignored, malformed JSON produces a clear error, and finalization calls `tinyasr_session_finish` after draining remaining audio.

TinyASR requires one language per session. Starting a session with a different source language stops the current pipeline and creates a new TinyASR session. The source text is kept in its original language.

## Translation scheduling

Jobs enter an unbounded channel from the STT handler:

- Final jobs are queued in strict FIFO order and never cancelled by newer partials. Each final job retries network or provider errors with exponential backoff.
- Partial jobs are coalesced in a single pending slot. Each new partial resets the debounce deadline. A final job removes a pending partial and cancels the active partial task immediately. A newer partial also cancels the active partial task.
- Each partial has a monotonic revision. Transcript store updates require the current revision, so late streaming deltas or completion callbacks from cancelled or superseded requests are ignored.
- Final translation results trigger TTS only when the session is still running and the segment still exists in the store.

Provider streaming uses reqwest byte streams and an SSE parser that tolerates arbitrary chunk boundaries and split UTF-8 characters. Cancellation uses a token selected against network reads and sleeps. Error messages never include API keys; Gemini keys are sent as query parameters and error URLs are stripped before display.

## Provider adapters and model cache

The `TranslationProvider` interface has a consistent shape for model listing, ping, and streaming translation. Provider adapters are selected by provider id from the static catalog. The model cache key is a hash of provider id, normalized base URL, and API key hash. Entries expire after five minutes; manual refresh forces a network call; settings changes that modify a provider base URL or API key invalidate that provider's cache entries.

## TTS pipeline

The TTS worker runs on a Tokio task and owns a pure `TtsQueue`. It spawns one synthesis task at a time and sends completed WAV bytes to a dedicated rodio playback thread. Playback happens sequentially through a sink; replace-latest stops the current sink and cancels the active synthesis. A monitor task combines the speaking flag and the feedback guard setting to control the capture ducking gain.

TTS is disabled by default. All synthesis paths support cancellation so toggling TTS off or stopping a session takes effect immediately even if a provider request is in flight.

## Overlay window

The overlay is created lazily with the Tauri webview window builder using a separate query route on the same frontend bundle. It is frameless, transparent, always on top, skips the taskbar, and is initially hidden. Its height is computed from the number of lines, font size, and mode. The backend applies click-through with `set_ignore_cursor_events` and exposes drag through a Rust command that calls `start_dragging` on the overlay window. Global shortcuts toggle overlay visibility and click-through even when click-through is active.

## State and persistence

`AppState` owns settings, the transcript store, metrics, model cache, translation worker channel, TTS service, and the current pipeline handle. Settings are sanitized on every update and persisted as JSON in the application config directory. The transcript store keeps up to 500 recent segments.

A session lock serializes start and stop transitions. Fatal error handlers check the current session id before stopping a pipeline, preventing late errors from an old capture thread from affecting a new session.

## Resource budget

- CPU and memory are sampled once per second for the current process and shown in the status bar.
- Low CPU mode, beam width, and worker threads control TinyASR cost.
- Partial translation can be disabled to avoid provider calls on low-end machines.
- The audio ring buffer drops oldest samples instead of growing memory when inference is slower than real time.
- TTS queue limits and policies bound pending speech and prevent latency accumulation.

## Tests

- Resampler: downmix, 48 kHz and 44.1 kHz lengths and amplitude, DC preservation, streaming chunk equivalence, reset.
- TinyASR: event parsing, join semantics, worker dispatch and finish behavior.
- Model fetcher: mock HTTP server tests for caching, force refresh, TTL expiry, error mapping, and the fixed local provider.
- Translation: scheduler FIFO, partial coalescing and debounce, final priority, plus worker ordering and retry error tests with a mock provider server.
- SSE parser: arbitrary chunk boundaries, CRLF, comments, multiline data, unterminated final event.
- TTS queue: FIFO bound, drop-oldest, replace-latest, config shrink, clear.
- Transcript store: revision guards, draft lifecycle, segment limits.
- Export: SRT timestamps and skipping, TXT layout, JSON shape.
- Frontend: transcript event reducer and batching, model filtering and provider status, formatting helpers.

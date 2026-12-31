# TTS integration: VieNeu-TTS-Rust

Live Trans prefers VieNeu-TTS-Rust from `https://github.com/vuisme/VieNeu-TTS-Rust` for Vietnamese speech synthesis. VieNeu is a Rust-first local engine with a CLI and an OpenAI-compatible HTTP API.

## How Live Trans uses VieNeu

The backend does not link VieNeu as a crate. It runs the official binary as a local server and calls the OpenAI-compatible endpoint:

- Process command when auto-spawn is enabled:

  ```text
  vieneu serve --host <host> --port <port> --model <q8|base|nano|enhanced> --idle-timeout 120
  ```

- Readiness check: `GET /health` on the configured host and port.
- Synthesis request: `POST /v1/audio/speech` with `model` set to `tts-1`, `response_format` set to `wav`, the configured voice, speaking speed, and input text.
- The returned WAV audio is decoded and queued on a dedicated playback thread using rodio.

The server is started from the directory containing the binary so relative `models/` and `voices/` folders resolve correctly. Standard output and error are redirected to a temporary log file named `live-trans-vieneu-<pid>.log` in the system temp directory.

## Setup

1. Download a release from the VieNeu-TTS-Rust releases page. On Windows, the helper script does this automatically.
2. Place the binary, `assets/`, and `runtime/` directories under the Live Trans data directory `vieneu/`, or anywhere on `PATH`, in application resources, or next to the application. The binary path is auto-detected in this order: Settings > TTS explicit override, `VIENEU_BIN`, `VIENEU_HOME`, `PATH`, app data/resources/executable/working-directory locations. Leave the Settings path empty to use auto-detection.
3. Download a model:

   ```bash
   ./vieneu download --model q8
   ```

   The `q8` model is the default recommendation for low and mid-range machines. Use `base` for 48 kHz quality when enough RAM is available, or `nano` for very small machines.
4. In Settings > TTS, confirm the binary path, host, port, model, and voice. Use Check VieNeu status and Test voice.

The VieNeu server can also be started manually if auto-spawn is disabled:

```bash
./vieneu serve --host 127.0.0.1 --port 18080 --model q8 --idle-timeout 120 --auto-download
```

## Routing and fallbacks

- VieNeu is selected for Vietnamese target languages. For other target languages the primary VieNeu step is skipped and the configured fallback provider is used.
- The selected TTS provider can also be set directly to an OpenAI-compatible endpoint or the system speech engine.
- Fallback choices:
  - None.
  - OpenAI-compatible endpoint with base URL, API key, model, and voice.
  - System speech engine: Windows SAPI through `System.Speech` in PowerShell, or `espeak-ng`/`espeak` on Linux. The macOS system fallback is not implemented.
- If the primary provider fails, the fallback chain runs in order and errors from every attempted provider are included in the final message shown as a toast.

## Queue behavior and latency protection

Only final translated segments are spoken automatically. Manual Speak again uses the same synthesis pipeline but bypasses the TTS enabled flag.

Queue policies:

- FIFO: pending sentences are spoken in order. If the pending queue reaches the configured maximum, the newest incoming sentence is rejected and counted as dropped.
- Drop oldest: when the pending queue is full, the oldest pending sentences are discarded so newer context stays current. The sentence already being synthesized or played is not interrupted.
- Replace latest: pending sentences are cleared and the currently synthesizing or playing sentence is interrupted so only the newest sentence remains. This prevents TTS from lagging tens of seconds behind a fast speaker.

The queue state is bounded by the maximum pending setting. Dropped item counts are reported in the status bar. A TTS toggle immediately clears pending work and stops playback.

Synthesis runs asynchronously with a cancellation token. Replace-latest, disabling TTS, stopping a session, and shutdown cancel the active synthesis request.

## Feedback guard

When TTS plays through speakers, microphone or system capture could pick up the synthesized voice and create a translation loop. Live Trans provides a feedback guard in Settings > Audio:

- Enabled: the capture ducking gain is set to zero while TTS audio is playing.
- Disabled: capture stays active and the inspector warns that an echo loop is possible.

The guard applies to all capture sources because system loopback also captures TTS output routed to the same output device.

## Voice list

The default local server port is 18080 because port 8080 is frequently reserved or excluded by Windows networking rules. The default VieNeu voice is `hai_dang`. The inspector exposes the 33 preset voices from VieNeu-TTS-Rust (`hai_dang`, `adam_bua`, `thien_minh`, `thien_tam_duc`, and others) and keeps any custom value if it was already configured.

## License

VieNeu-TTS-Rust is distributed under Apache License 2.0. Its models and third-party components have their own license terms documented in the upstream repository. Review them before redistribution.

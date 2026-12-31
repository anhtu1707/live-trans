# Build and packaging

## Toolchain requirements

- Rust 1.88 or newer with the MSVC toolchain on Windows or GNU toolchain on Linux.
- Node.js 20 or newer with npm.
- Windows 10/11: WebView2 Runtime and Visual Studio Build Tools with the Desktop development with C++ workload.
- Linux (Debian/Ubuntu family) packages:

  ```bash
  sudo apt update
  sudo apt install -y build-essential curl wget file pkg-config libwebkit2gtk-4.1-dev \
    libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev libasound2-dev \
    pipewire pipewire-pulse pulseaudio-utils
  ```

  The loopback capture backend loads PipeWire and PulseAudio client libraries dynamically at runtime. The `libasound2-dev` package is required to compile cpal microphone support. On Fedora, use the equivalent `webkit2gtk4.1-devel`, `alsa-lib-devel`, `openssl-devel`, and desktop development groups.

- No Vite toolchain is used. The frontend is typechecked with TypeScript and bundled deterministically with esbuild.

## Frontend and Tauri shell

```powershell
npm install
npm run build
npm run dev
```

`npm run build` runs `tsc --noEmit` and `node scripts/build.mjs`, producing `dist/index.html`, `dist/assets/main.js`, and `dist/assets/main.css`. `npm run dev` builds the frontend and launches `tauri dev` using the bundled static frontend. No development web server is required.

Release packaging:

```powershell
npm run tauri build
```

Artifacts are written under `src-tauri/target/release/bundle/` (installer formats depend on the host platform). To build only the executable without installers:

```powershell
npm run tauri build -- --no-bundle
```

## TinyASR runtime library

The application loads the TinyASR C API as a shared library at runtime. It expects API version 10 or newer.

1. Clone the upstream repository:

   ```bash
   git clone https://github.com/dkaraush/tinyasr.git
   cd tinyasr
   ```

2. Add the `cdylib` crate type to the `[lib]` section of `Cargo.toml`:

   ```toml
   [lib]
   crate-type = ["rlib", "staticlib", "cdylib"]
   ```

3. Build the C API:

   ```bash
   cargo build --release --features c-api
   ```

   The shared library is produced at `target/release/tinyasr.dll` on Windows, `target/release/libtinyasr.so` on Linux, or `target/release/libtinyasr.dylib` on macOS.

4. Copy the library to the Live Trans data directory:

   - Windows: `%APPDATA%\com.livetrans.desktop\native\tinyasr.dll`
   - Linux: `~/.local/share/com.livetrans.desktop/native/libtinyasr.so`
   - macOS: `~/Library/Application Support/com.livetrans.desktop/native/libtinyasr.dylib`

   The application auto-detects `tinyasr.dll` / `libtinyasr.so` / `libtinyasr.dylib` in `LIVE_TRANS_TINYASR_LIB`, the app data `native/` folder, application resources, the executable folder, and a relative `native/` folder. The Settings > Speech path is optional and acts as an explicit override; leave it empty for auto-detection.

5. Download the recognizer and VAD model files from `https://github.com/dkaraush/tinyasr/tree/main/models`. The repository stores them gzip-compressed. Decompress the required language files and `silero_vad.onnx.gz` into the data directory `models/` folder. For example, for English source recognition:

   - `en-ru-uk.tzf.gz` becomes `en-ru-uk.tzf` (supports English, Russian, Ukrainian)
   - `silero_vad.onnx.gz` becomes `silero_vad.onnx`

   On Windows, the helper script automates the library and model setup:

   ```powershell
   powershell -ExecutionPolicy Bypass -File scripts/setup-tinyasr.ps1
   powershell -ExecutionPolicy Bypass -File scripts/setup-models.ps1 -Languages en,vi
   ```

6. Restart Live Trans. Leave the paths in Settings > Speech empty to auto-detect the library in `native/` and the models in `models/`. The model file is chosen automatically from the source language (for example English maps to `en-ru-uk.tzf`, Vietnamese to `vi.tzf`). Set an explicit path only when you want to override auto-detection.

## VieNeu-TTS-Rust

Download a release from `https://github.com/vuisme/VieNeu-TTS-Rust/releases/latest` and extract it into the Live Trans data directory `vieneu/` folder. On Windows the helper script downloads the Windows archive and optionally downloads the `q8` model:

```powershell
powershell -ExecutionPolicy Bypass -File scripts/setup-vieneu.ps1
```

The application starts `vieneu serve` automatically when the first sentence is spoken if auto-spawn is enabled. The server models live beside the binary under `models/`. See [TTS.md](TTS.md).

## Tests and verification

```powershell
npm run typecheck
npm run test:frontend
cargo test --manifest-path src-tauri/Cargo.toml
```

`npm run check` runs the typecheck, frontend tests, and Rust tests together.

## Configuration locations

| Purpose | Windows | Linux |
| --- | --- | --- |
| Data directory (models, native library, VieNeu) | `%APPDATA%\com.livetrans.desktop` | `~/.local/share/com.livetrans.desktop` |
| Config directory (`settings.json`) | `%APPDATA%\com.livetrans.desktop` | `~/.config/com.livetrans.desktop` |

The settings file stores provider base URLs, API keys, selected models, audio source, overlay settings, and TTS configuration. It is created on first launch. Treat it as sensitive because API keys are stored in plain text for local desktop use.

## Full offline package with bundled runtimes

The release package can include the TinyASR runtime, models, and VieNeu-TTS-Rust with its q8 model so the installed application works without network access or manual path setup.

Stage runtime files under `src-tauri/resources/`:

```text
src-tauri/resources/
  native/tinyasr.dll
  models/*.tzf                     all TinyASR recognizer models
  models/silero_vad.onnx
  vieneu/vieneu.exe
  vieneu/assets/
  vieneu/runtime/
  vieneu/models/sea_g2p.bin
  vieneu/models/vieneu-tts-v3-turbo/gguf/vieneu-v3-turbo-q8_0.gguf
  licenses/
  THIRD_PARTY_NOTICES.md
```

`tauri.conf.json` includes `resources/**/*`, and the backend searches both the executable directory and `resources/` inside the application resource directory. Build the Windows installer with:

```powershell
npm run tauri build -- --bundles nsis
```

The output is written to `src-tauri/target/release/bundle/nsis/`. A portable full package is a folder containing `live-trans.exe` and the `native/`, `models/`, and `vieneu/` folders next to it. The repository `.gitignore` excludes `src-tauri/resources/` and `release/` because these binary payloads are large; stage them from the installed app data or the setup scripts before packaging.
## Platform capture notes

- Windows 10/11 x64: microphone capture uses cpal. System audio uses WASAPI loopback. Per-application capture uses the WASAPI Process Loopback API with the target process tree included. The Windows process loopback API requires Windows 11 or Windows Server 2022 (build 20348 or newer). On older Windows 10 builds such as 19045, the Applications picker shows a notice and the backend captures system audio instead with a clear session warning (when fallback is enabled).
- Linux x86_64: the capture backend uses runtime-loaded PipeWire or PulseAudio client libraries. Per-application capture resolves application process IDs to PipeWire clients or PulseAudio sink inputs and follows child helpers to the owning root application.
- macOS: microphone capture uses cpal; system and application loopback behavior depends on the capture backend and OS version. The system TTS fallback is not implemented on macOS; use VieNeu-TTS or an OpenAI-compatible TTS server.

# System / Master Build Prompt: Live Trans (Desktop App)

## 1. Mục tiêu sản phẩm
Xây dựng **Live Trans**, một ứng dụng desktop đa nền tảng (ưu tiên Windows & Linux, tối ưu cho máy cấu hình thấp/tầm trung, có thể tận dụng GPU khi có nhưng chạy mượt trên CPU) chuyên dịch giọng nói & âm thanh hệ thống theo thời gian thực.

Ứng dụng phải đáp ứng trọn vẹn các chức năng:
1. **Thu âm thanh trực tiếp realtime** từ:
   - Microphone vật lý / virtual mic.
   - **Ứng dụng PC cụ thể (per-app audio loopback)** được chọn trực tiếp trong danh sách đang phát âm thanh (kèm chế độ System Audio fallback).
2. **Nhận diện giọng nói (STT) realtime** bằng `TelegramMessenger/TinyASR` (offline CPU, streaming + chốt câu, giữ nguyên ngôn ngữ gốc).
3. **Dịch realtime** qua **Multi-Provider** với **Auto-Fetch Model** để người dùng chọn model dịch ngay trên UI.
4. **Hiển thị song song** text âm thanh gốc (source) và text đã dịch (target), có trạng thái draft/final rõ ràng, lưu lịch sử & xuất transcript/SRT.
5. **Overlay nổi trên màn hình** (always-on-top, click-through tùy chọn, kéo thả tự do, khóa vị trí, chỉnh font/opacity/scale/hướng hiển thị).
6. **TTS cho text đã dịch** có nút bật/tắt nhanh, hàng đợi đọc chống chồng âm, ưu tiên tích hợp `vuisme/VieNeu-TTS-Rust` cho tiếng Việt (kèm fallback provider nếu cần).

---

## 2. Stack & Kiến trúc bắt buộc
- **Shell Desktop:** Rust + Tauri (v2) — tuyệt đối không dùng Electron nặng nề.
- **Frontend:** React.js + TypeScript (không dùng Vue, không dùng Vite nếu dự án chuẩn hóa theo toolchain riêng; giữ build deterministic, CSS tokens rõ ràng).
- **Audio Capture Engine (Rust):**
  - Mic: `cpal` / OS native input.
  - Per-App Loopback (Windows): WASAPI Process Loopback API (lọc theo PID/process tree, xử lý trường hợp app spawn sub-process).
  - Linux: PipeWire/PulseAudio monitor stream theo node/app nếu khả dụng.
  - Resampler/DSP: downmix mono, resample chuẩn về `16 kHz` float32 cho ASR, tách riêng bus audio để metering (VU/RMS) và ghi/routing TTS.
- **STT Engine:** Tích hợp `TelegramMessenger/TinyASR` (Rust/C API wrapper hoặc sidecar/FFI an toàn bộ nhớ):
  - Quản lý session theo ngôn ngữ (1 ngôn ngữ / 1 session; đổi ngôn ngữ thì rotate session sạch).
  - Xử lý sự kiện `partial` (draft), `commit` (chốt câu + word timestamps), `eou` (kết thúc lượt).
  - Tích hợp VAD + ngắt câu hợp lý để giảm lặp chữ và trễ.
- **Translation Engine (Multi-Provider + Auto-Fetch):**
  - Chuẩn hóa interface `TranslationProvider` với các adapter:
    - OpenAI-compatible (LM Studio, vLLM, Ollama, OpenRouter, custom base URL).
    - OpenAI, Anthropic, Gemini, DeepSeek (nếu có API key).
    - Local/offline fallback nếu cấu hình.
  - **Auto-Fetch Model:** Gọi endpoint `/models` (hoặc API tương ứng của từng provider), cache có TTL, hỗ trợ refresh thủ công, lọc/tìm kiếm, lưu model đã chọn theo từng provider, hiển thị trạng thái kết nối & latency.
  - **Streaming / Debounced Translation:** Dịch ngay khi có `commit` (và tùy chọn dịch nháp có debounce + hủy request cũ bằng `AbortController`/cancellation token để tránh race condition).
- **TTS Engine:** Tích hợp `vuisme/VieNeu-TTS-Rust` (local/Rust-first cho tiếng Việt), có toggle On/Off tức thì, queue FIFO + policy `replace-latest` hoặc `drop-old` khi câu dịch dồn quá nhanh để không bị trễ hàng chục giây.

---

## 3. Thiết kế giao diện (UI/UX) — Bắt buộc tuân thủ
- **Tuyệt đối KHÔNG emoji** ở mọi nơi: không trong label, nút, badge, toast, tray, placeholder, log hay docs UI.
- **Chỉ dùng icon vector** (bộ icon đồng nhất nét vẽ, ví dụ Lucide/Phosphor/custom SVG 1.5px stroke) kết hợp typography sắc nét.
- **Không "AI slop" UI:** Không gradient tím-xanh sến, không glassmorphism lòe loẹt, không card bo tròn quá đà, không glow neon thừa, không layout dashboard rỗng ruột.
- **Thẩm mỹ kỹ thuật cao cấp (Precision Studio / Broadcast Utility):**
  - Dark mode mặc định (nền charcoal trung tính, border hairline 1px, contrast đạt WCAG AA), có Light mode gọn.
  - Layout 3 vùng rõ ràng trên cửa sổ chính:
    1. **Top Control Bar:** Chọn nguồn audio (Mic / App Picker + refresh), chọn ngôn ngữ nguồn -> đích, Provider + Model dropdown (kèm nút Auto-Fetch & ping), nút Start/Stop, toggle Overlay, toggle TTS, meter âm thanh realtime.
    2. **Main Split / Stream View:** Cột/dòng **Source Transcript** (nhạt hơn khi `partial`, sắc nét khi `commit`) đối chiếu trực tiếp **Translated Output** + timestamp + nút copy/speak lại/pin.
    3. **Collapsible Inspector / Settings Drawer:** Audio routing & VAD tuning, Provider keys & base URLs, TinyASR/VieNeu-TTS model paths & device/thread config, Overlay appearance, Export (TXT/SRT/JSON).
- **Overlay Window (Tauri multi-window):**
  - Frameless, transparent, always-on-top, drag region mượt, nút lock/unlock vị trí, click-through hotkey, chỉnh số dòng hiển thị (1-6 dòng), font size, nền mờ, chế độ chỉ hiện bản dịch hoặc song ngữ.

---

## 4. Xử lý Concurrency, Độ trễ & Độ ổn định
- **Backpressure & Isolation:** Audio capture -> Ring Buffer -> STT Worker -> Translation Worker (coalescing/cancel stale) -> UI Event Batcher + TTS Queue. Không bao giờ block UI thread hay audio callback.
- **Audio Ducking / Feedback Guard:** Khi bật TTS loa ngoài mà đang thu Mic, cảnh báo hoặc hỗ trợ mute/duck mic tự động để tránh vòng lặp tự dịch.
- **Session Recovery:** Tự reconnect/retry có backoff cho provider dịch; nếu mất model/checkpoint thì báo lỗi rõ ràng kèm đường dẫn kiểm tra.
- **Resource Budget:** Hiển thị chỉ số CPU/RAM/latency ước lượng gọn trong status bar; hỗ trợ giảm số thread hoặc tắt preview dịch `partial` khi máy yếu.

---

## 5. Cấu trúc thư mục & Deliverable yêu cầu
Tổ chức mã nguồn sạch theo workspace/module:
- `src-tauri/`: `audio/` (mic + per-app loopback + resampler), `stt/` (TinyASR integration), `mt/` (multi-provider client + model fetcher), `tts/` (VieNeu-TTS-Rust integration + queue), `overlay/` (window management, drag, click-through), `commands.rs`, `state.rs`.
- `src/`: `components/` (AudioSourcePicker, ProviderModelSelector, TranscriptStream, OverlayView, SettingsPanel), `hooks/`, `services/`, `styles/tokens.css`.
- `docs/`: hướng dẫn build, cấu hình checkpoint TinyASR & VieNeu-TTS-Rust, lưu ý license/tuân thủ khi phân phối.

### Tiêu chuẩn hoàn thiện
- Viết code chạy được thật (không để placeholder `TODO` ở luồng chính).
- Kèm unit/integration test cho resampler, provider model fetcher, translation queue ordering và TTS queue drop/replace policy.
- Kiểm tra kỹ mọi chuỗi hiển thị để đảm bảo **0 emoji** và mọi hành động đều có feedback trạng thái rõ ràng.
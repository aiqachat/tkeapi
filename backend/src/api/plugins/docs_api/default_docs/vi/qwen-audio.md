# Âm thanh & TTS Qwen

Hỗ trợ OpenAI tương thích (âm thanh nhị phân) và Alibaba DashScope gốc (JSON truyền thẳng). [Tài liệu chính thức](https://help.aliyun.com/zh/model-studio/qwen-tts)

## Tra cứu nhanh mô hình & tuyến

| Mô hình | Năng lực | Tương thích OpenAI (Nhị phân) | DashScope gốc (JSON) | Thông số | Tính phí |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `qwen-audio-3.1-tts-flash` | TTS tốc độ cao, `instructions` | `POST /v1/audio/speech` | `POST /api/v1/services/audio/tts/SpeechSynthesizer` | Giọng 3.1; `mp3`/`wav`/`pcm`; `16000`/`24000`/`48000` | Token vào/ra |
| `qwen-audio-3.1-tts-plus` | TTS giàu biểu cảm, `instructions` | `POST /v1/audio/speech` | `POST /api/v1/services/audio/tts/SpeechSynthesizer` | Như trên | Ký tự (không ASCII=2, ASCII=1) |
| `qwen-audio-3.1-tts-next` | Tạo âm thanh toàn cảnh (thoại/SFX/môi trường/stereo/≤3 tham chiếu) | `POST /v1/audio/speech` | `POST /api/v1/services/audio/tts/SpeechSynthesizer` | Không cần giọng cố định; `wav`/`mp3`/`pcm`; `24000`/`48000`; 1/2 kênh | Token vào/ra |

> [!TIP]
> Lấy tệp âm thanh trực tiếp dùng `POST /v1/audio/speech`; lấy JSON gốc (`request_id`/`output.audio`/`usage`) hoặc SDK DashScope dùng `/api/v1/services/audio/tts/SpeechSynthesizer`. Xác thực: `Authorization: Bearer sk-your_token`.

---

## 1. Tổng hợp giọng nói 3.1 (`qwen-audio-3.1-tts-flash` / `plus`)

### Tương thích OpenAI (`POST /v1/audio/speech`)
```bash
curl -X POST https://{{domain}}/v1/audio/speech \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" -o output.mp3 \
  -d '{
    "model": "qwen-audio-3.1-tts-flash",
    "input": "Xin chào, chào mừng đến với Qwen TTS 3.1.",
    "voice": "longanhuan_v3.1",
    "response_format": "mp3",
    "sample_rate": 24000,
    "instructions": "Dịu dàng tự nhiên, tốc độ vừa phải"
  }'
```
* Đổi `qwen-audio-3.1-tts-plus` cho bản giàu biểu cảm; thiếu `voice` hoặc truyền giọng OpenAI/Doubao sẽ tự dùng `longanhuan_v3.1`; mặc định `mp3`/`24000`.

### DashScope gốc (`POST /api/v1/services/audio/tts/SpeechSynthesizer`)
```bash
curl -X POST https://{{domain}}/api/v1/services/audio/tts/SpeechSynthesizer \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "qwen-audio-3.1-tts-flash",
    "input": { "text": "Xin chào, chào mừng đến với Qwen TTS 3.1.", "voice": "longanhuan_v3.1", "format": "mp3", "sample_rate": 24000, "instructions": "Dịu dàng tự nhiên, tốc độ vừa phải" }
  }'
```
* Truyền thẳng JSON gốc (`request_id`, `output.audio.url`/`data`, `usage`); `plus` ưu tiên `usage.characters` (không ASCII=**2**, ASCII=**1**).

---

## 2. Tạo âm thanh (`qwen-audio-3.1-tts-next`)

Tạo hội thoại nhiều người, lời dẫn, môi trường stereo và hiệu ứng âm thanh (≤3 âm thanh tham chiếu).

### Tương thích OpenAI (`POST /v1/audio/speech`)
```bash
curl -X POST https://{{domain}}/v1/audio/speech \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" -o scene.wav \
  -d '{
    "model": "qwen-audio-3.1-tts-next",
    "input": "Quán cà phê đêm mưa, @voice1 nói dịu dàng: Lâu rồi không gặp. Tiếng piano nhẹ vang lên.",
    "audio_urls": ["https://example.com/voice.wav"],
    "response_format": "wav",
    "sample_rate": 48000,
    "channels": 2
  }'
```
* `audio_urls` tùy chọn (≤3); mặc định `wav`/`48000`/`channels: 2` (stereo, hoặc `1` mono).

### DashScope gốc (`POST /api/v1/services/audio/tts/SpeechSynthesizer`)
```bash
curl -X POST https://{{domain}}/api/v1/services/audio/tts/SpeechSynthesizer \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "qwen-audio-3.1-tts-next",
    "input": {
      "text_prompt": "Phố mưa nhẹ, @voice1 điềm tĩnh hỏi: Kế hoạch xong chưa? @voice2 cười đáp: Đã kiểm tra, mai chạy.",
      "references": [{ "audio_url": "https://example.com/a.wav" }, { "audio_url": "https://example.com/b.wav" }],
      "format": "wav", "sample_rate": 48000, "channels": 2
    }
  }'
```
* Tự động chuyển `@音频1`–`@音频3` sang `@voice1`–`@voice3`; tự bổ sung `@voiceN` ở đầu nếu có tham chiếu mà chưa nhắc trong prompt.

---

## 3. Tra cứu nhanh giọng đọc

Chỉ dùng cho `flash`/`plus` (`next` điều khiển qua prompt hoặc `references`). Danh mục bên dưới mặc định chọn **Qwen 3.1**, hỗ trợ tìm, sao chép và nghe thử.

| Nhóm | Giọng phổ biến (nhấn để sao chép) |
| :--- | :--- |
| **Nữ tiếng Trung** | Longanhuan `longanhuan_v3.1` · Longanqian `longanqian_v3.1` · Longanlingxin `longanlingxin_v3.1` · Longanfengyue `longanfengyue_v3.1` · Longanyun `longanyun_v3.1` |
| **Nam tiếng Trung** | Xunanchuan `xunanchuan_v3.1` · Longanran `longanran_v3.1` · Longanyang `longanyang_v3.1` |
| **Tiếng Anh / Đa ngữ** | Beth `beth_v3.1` · Betty `betty_v3.1` · Cally `cally_v3.1` |

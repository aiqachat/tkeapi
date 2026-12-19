# Qwen 음성 합성 및 오디오

OpenAI 호환(바이너리 오디오)과 Alibaba DashScope 네이티브(JSON 패스스루) 지원. [공식 문서](https://help.aliyun.com/zh/model-studio/qwen-tts)

## 모델 및 경로 빠른 참조

| 모델 | 기능 | OpenAI 호환 (바이너리) | DashScope 네이티브 (JSON) | 사양 | 과금 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `qwen-audio-3.1-tts-flash` | 초고속 음성 합성, `instructions` | `POST /v1/audio/speech` | `POST /api/v1/services/audio/tts/SpeechSynthesizer` | 3.1 음색; `mp3`/`wav`/`pcm`; `16000`/`24000`/`48000` | 입출력 토큰 |
| `qwen-audio-3.1-tts-plus` | 고표현력 음성 합성, `instructions` | `POST /v1/audio/speech` | `POST /api/v1/services/audio/tts/SpeechSynthesizer` | 상동 | 문자 (비ASCII=2, ASCII=1) |
| `qwen-audio-3.1-tts-next` | 전장면 오디오 생성 (대화/효과음/환경음/스테레오/참조 ≤3) | `POST /v1/audio/speech` | `POST /api/v1/services/audio/tts/SpeechSynthesizer` | 고정 음색 불필요; `wav`/`mp3`/`pcm`; `24000`/`48000`; 1/2ch | 입출력 토큰 |

> [!TIP]
> 오디오 직접 다운로드는 `POST /v1/audio/speech`, 네이티브 JSON(`request_id`/`output.audio`/`usage`)이나 SDK는 `/api/v1/services/audio/tts/SpeechSynthesizer` 사용. 인증: `Authorization: Bearer sk-your_token`.

---

## 1. 음성 합성 3.1 (`qwen-audio-3.1-tts-flash` / `plus`)

### OpenAI 호환 (`POST /v1/audio/speech`)
```bash
curl -X POST https://{{domain}}/v1/audio/speech \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" -o output.mp3 \
  -d '{
    "model": "qwen-audio-3.1-tts-flash",
    "input": "안녕하세요, Qwen 음성 합성 3.1에 오신 것을 환영합니다.",
    "voice": "longanhuan_v3.1",
    "response_format": "mp3",
    "sample_rate": 24000,
    "instructions": "부드럽고 자연스럽게, 적당한 속도"
  }'
```
* `qwen-audio-3.1-tts-plus`로 고표현력 전환; `voice` 생략 또는 OpenAI/Doubao 음색 시 `longanhuan_v3.1` 자동 폴백; 기본 `mp3`/`24000`.

### DashScope 네이티브 (`POST /api/v1/services/audio/tts/SpeechSynthesizer`)
```bash
curl -X POST https://{{domain}}/api/v1/services/audio/tts/SpeechSynthesizer \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "qwen-audio-3.1-tts-flash",
    "input": { "text": "안녕하세요, Qwen 음성 합성 3.1에 오신 것을 환영합니다.", "voice": "longanhuan_v3.1", "format": "mp3", "sample_rate": 24000, "instructions": "부드럽고 자연스럽게, 적당한 속도" }
  }'
```
* 네이티브 JSON(`request_id`, `output.audio.url`/`data`, `usage`) 반환; `plus`는 `usage.characters` 우선(비ASCII=**2**, ASCII=**1**).

---

## 2. 오디오 생성 (`qwen-audio-3.1-tts-next`)

다인 대화, 내레이션, 스테레오 환경음 및 효과음 생성(참조 오디오 ≤3).

### OpenAI 호환 (`POST /v1/audio/speech`)
```bash
curl -X POST https://{{domain}}/v1/audio/speech \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" -o scene.wav \
  -d '{
    "model": "qwen-audio-3.1-tts-next",
    "input": "비 오는 밤 카페, @voice1 이 부드럽게 말한다: 오랜만이야. 잔잔한 피아노가 흐른다.",
    "audio_urls": ["https://example.com/voice.wav"],
    "response_format": "wav",
    "sample_rate": 48000,
    "channels": 2
  }'
```
* `audio_urls` 선택(≤3); 기본 `wav`/`48000`/`channels: 2`(스테레오, `1` 모노 가능).

### DashScope 네이티브 (`POST /api/v1/services/audio/tts/SpeechSynthesizer`)
```bash
curl -X POST https://{{domain}}/api/v1/services/audio/tts/SpeechSynthesizer \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "qwen-audio-3.1-tts-next",
    "input": {
      "text_prompt": "비 내리는 거리, @voice1 이 차분히 묻는다: 일정 확정됐나요? @voice2 가 웃으며 답한다: 확인 완료, 내일 진행합니다.",
      "references": [{ "audio_url": "https://example.com/a.wav" }, { "audio_url": "https://example.com/b.wav" }],
      "format": "wav", "sample_rate": 48000, "channels": 2
    }
  }'
```
* `@音频1`–`@音频3`은 자동으로 `@voice1`–`@voice3`로 변환; 참조 오디오가 있으나 태그 누락 시 앞에 자동 추가.

---

## 3. 음색 빠른 참조

`flash`/`plus` 전용(`next`는 프롬프트 또는 `references`로 제어). 아래 카탈로그는 **Qwen 3.1** 기본 표시, 검색·복사·미리듣기 지원.

| 분류 | 주요 음색 (클릭 복사) |
| :--- | :--- |
| **중국어 여성** | 룽안환 `longanhuan_v3.1` · 룽안첸 `longanqian_v3.1` · 룽안링신 `longanlingxin_v3.1` · 룽안펑웨 `longanfengyue_v3.1` · 룽안윈 `longanyun_v3.1` |
| **중국어 남성** | 쉬난촨 `xunanchuan_v3.1` · 룽안란 `longanran_v3.1` · 룽안양 `longanyang_v3.1` |
| **영어 / 다국어** | Beth `beth_v3.1` · Betty `betty_v3.1` · Cally `cally_v3.1` |

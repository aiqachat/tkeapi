# Doubao 음성 합성 및 오디오

OpenAI 호환(바이너리 오디오) 및 Volcengine 네이티브(JSONL/SSE/JSON 패스스루) 경로를 모두 지원합니다. [오디오 생성 1.5 공식 문서](https://docs.volcengine.com/docs/ark/generate-audio-api?lang=zh) · [3.0 공식](https://docs.volcengine.com/docs/doubao-voice/seed-tts-3-0-http-streaming?lang=zh) · [2.0 공식](https://www.volcengine.com/docs/6561/1598757)

## 모델 및 라우트 요약

| 모델 | 기능 | OpenAI 호환 (바이너리) | Volcengine 네이티브 (패스스루) | 음색 / 형식 / 속도 | 과금 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `doubao-seed-audio-1-5-261128` (오디오 생성 추천) | 최대 6분 생성, 오디오/이미지/비디오 참조, 트랙 분리(≤6), 30개 언어 비디오 더빙 | `POST /v1/audio/speech` | `POST /api/v3/contents/generations` (JSON) | 2.0 `speaker://` (≤6개); `wav`/`mp3`/`pcm`/`ogg_opus`; `-50`–`100` | `usage.duration_ms` 작업별 4구간/분 |
| `doubao-seed-tts-3.0` (추천) | 100+ 언어·방언, 감정 태그, `instructions`, 타임스탬프 | `POST /v1/audio/speech` | `POST /api/v3/text-to-speech/{voice_id}/streaming` (JSONL) | **3.0 전용**; `mp3`/`ogg_opus`/`pcm`; `0.5`–`2.0` | 입력 문자 (한자=2, 기타=1) |
| `seed-tts-2.0` | 다국어 TTS, SSE/Chunked, `mix_speaker` | `POST /v1/audio/speech` | `POST /api/v3/tts/unidirectional/sse` (SSE)<br>`POST /api/v3/tts/unidirectional` (Chunked) | 2.0 음색; `mp3`/`wav`/`pcm`/`ogg_opus`; `-50`–`100` | 업스트림 `usage.text_words` |
| `seed-audio-1.0` | 대화·효과음·환경음(≤120초), 이미지/오디오 참조 | `POST /v1/audio/speech` | `POST /api/v3/tts/create` (JSON) | 선택 2.0 `speaker`(`@音频N` 필수); 동일 | 업스트림 `original_duration` 초 |

> [!TIP]
> 바이너리 오디오 파일은 `POST /v1/audio/speech`, Volcengine SDK나 `alignment` 타임스탬프·원본 JSON은 `/api/v3/...` 사용. 인증은 `Authorization: Bearer sk-...` 또는 `X-Api-Key: sk-...` (2.0 네이티브는 `X-Api-Key` 권장).

---

## 1. 오디오 생성 1.5 (`doubao-seed-audio-1-5-261128`)

Volcengine Ark 동기 API로 **텍스트 오디오 생성, 멀티모달 참조(이미지/오디오/비디오), 오디오 트랙 분리, 30개 언어 비디오 더빙**의 4가지 상호 배타 작업을 지원합니다(최대 6분, 프롬프트 10,000자).

### OpenAI 호환 빠른 호출 (`POST /v1/audio/speech`)
바이너리 오디오를 바로 반환합니다:
```bash
curl -X POST https://{{domain}}/v1/audio/speech \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" -o scene.wav \
  -d '{
    "model": "doubao-seed-audio-1-5-261128",
    "input": "여성 내레이터(@音频1, 부드럽고 자연스럽게): [0.5s:5.0s] Doubao 오디오 생성 1.5에 오신 것을 환영합니다.",
    "voice": "zh_female_vv_uranus_bigtts",
    "response_format": "wav",
    "sample_rate": 44100,
    "watermark": false
  }'
```
* **호환 안내**: `voice`에 2.0 화자 ID 전달 시 `speaker://` 자동 부착. `image_url`(≤1), `audio_urls`(≤6), `video_url`(≤1), `watermark`(`true` 워터마크 추가 / `false` 미추가, 기본값 `false`) 평면 전달 지원. 기본 포맷 `wav`(기본 `44100` Hz, `40000` 제거, `ogg_opus`는 `48000` 고정).

### Volcengine Ark 네이티브 (`POST /api/v3/contents/generations`)
원본 JSON(`content.audios[]`, `content.video_url`, `content.subtitles[]`, `usage.duration_ms`)을 그대로 패스스루합니다. **트랙 분리(`separate_audio`), 비디오 더빙(`dubbing_video` + `dubbing_config`), 자막/비디오 출력은 이 경로를 사용하세요.**

```bash
curl -X POST https://{{domain}}/api/v3/contents/generations \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "doubao-seed-audio-1-5-261128",
    "content": [
      { "type": "text", "text": "@音频1 목소리로 비 내리는 밤 배경음과 함께 낭독: 드디어 도착했습니다." },
      { "type": "audio_url", "audio_url": { "url": "speaker://zh_female_vv_uranus_bigtts" }, "role": "reference_audio" },
      { "type": "video_url", "video_url": { "url": "https://example.com/scene.mp4" }, "role": "reference_video" }
    ],
    "output_format": "wav",
    "audio_config": { "sample_rate": 44100 },
    "include": ["video_url", "subtitles.srt"]
  }'
```
* **과금 기준**: `usage.duration_ms` 초 단위 올림 후 분 환산(배속 무관, 실패/검수 차단 시 0원) — 텍스트/비디오 미포함 참조 `1.00`, 비디오 포함 참조 `6.00`, 비디오 더빙 `4.00`, 오디오 트랙 분리 `0.35` CNY/분. 이미지는 오디오/비디오와 동시 사용 불가, 출력 URL은 24시간(100회) 유효.

---

## 2. 음성 합성 3.0 (`doubao-seed-tts-3.0`)

### OpenAI 호환 (`POST /v1/audio/speech`)
```bash
curl -X POST https://{{domain}}/v1/audio/speech \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" -o output.mp3 \
  -d '{
    "model": "doubao-seed-tts-3.0",
    "input": "안녕하세요, Doubao 음성 합성 3.0입니다.",
    "voice": "multi_female_tuanzi_v3_uranus_bigtts",
    "response_format": "mp3",
    "sample_rate": 24000,
    "speed": 1.0,
    "instructions": "부드럽고 자연스럽게"
  }'
```
* 호환 참고: `wav`→`mp3` 폴백, `pcm`은 `bit_rate` 생략, `instructions` 문자열/배열 지원. 아래 `output_format`/`voice_settings` 필드 및 `session_id`/`pronunciation_dictionary`/`watermark`/`text_normalization`/`enable_markdown_filter`/`silence_duration` 최상위 전달 가능.

### Volcengine 네이티브 (`POST /api/v3/text-to-speech/{voice_id}/streaming`)
```bash
curl -X POST https://{{domain}}/api/v3/text-to-speech/multi_female_tuanzi_v3_uranus_bigtts/streaming \
  -H "X-Api-Key: sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "text": "안녕하세요, Doubao 음성 합성 3.0입니다.",
    "model_id": "doubao-seed-tts-3.0",
    "language_code": "auto",
    "output_format": { "format": "mp3", "sample_rate": 24000, "bit_rate": 64000 },
    "voice_settings": { "speed": 1.0, "volume": 1.0, "pitch": 0, "instructions": ["부드럽고 자연스럽게"] },
    "enable_subtitle": true
  }'
```
* JSONL 이벤트(`ready`/`audio` Base64/`alignment`/`final`) 원형 패스스루. 스트림 내 `{"event":"error",...}` 발생 시 자동 0원 환불.

| 파라미터 | 필수 | 설명 |
| :--- | :--- | :--- |
| `voice_id`(경로)/`voice` | **예** | 3.0 전용 음색 또는 복제 ID (1.0/2.0 미지원) |
| `text` / `input` | **예*** | 텍스트 (≤10,000자, 감정 태그 지원); 네이티브에서 `ssml`과 상호 배타 |
| `ssml` | 아니요 | 네이티브용 SSML (`text`와 상호 배타) |
| `model_id` / `model` | 아니요* | 호환은 `doubao-seed-tts-3.0` 필수; 네이티브 생략 가능 (동일 기본값) |
| `language_code` | 아니요 | 언어/방언, 기본 `auto` (예: `zh-CN-x-sichuan`) |
| `output_format` | 아니요 | `format`(`mp3`/`ogg_opus`/`pcm`), `sample_rate`(`ogg_opus` 고정 `48000`, 기본 `24000`), `bit_rate`(`64000`/`160000`) |
| `voice_settings` | 아니요 | `speed`/`volume`(`0.5`–`2.0`), `pitch`(`-12`–`12`), `instructions`(배열), `similarity_boost`, `dialect_boost` |
| `enable_subtitle` | 아니요 | `true` `alignment` 타임스탬프 출력 / `false` 미출력(기본값 `false`, 네이티브 JSONL 전용) |

> [!NOTE]
> **3.0 문자 과금**: 한자(일본어 한자 포함) = **2**, 기타(영문/숫자/가나/기호/공백/줄바꿈) = **1**. 예: `你好，world!` = **11**, `日本のアニメ` = **8**.

---

## 3. 음성 합성 2.0 (`seed-tts-2.0`)

### OpenAI 호환 (`POST /v1/audio/speech`)
```bash
curl -X POST https://{{domain}}/v1/audio/speech \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" -o output.mp3 \
  -d '{
    "model": "seed-tts-2.0",
    "input": "안녕하세요, Doubao 음성 합성 2.0입니다.",
    "voice": "zh_female_vv_uranus_bigtts",
    "response_format": "mp3",
    "sample_rate": 24000,
    "speed": 0
  }'
```
* `speed`는 `audio_params.speech_rate`(`-50`–`100`, `0` 기본, `100`=2x, `-50`=0.5x) 매핑; `mix_speaker` 지원.

### Volcengine 네이티브 (`SSE` / `Chunked`)
* **경로**: `POST /api/v3/tts/unidirectional/sse` (SSE) 또는 `/api/v3/tts/unidirectional` (Chunked); `X-Api-Resource-Id` 또는 `model`로 지정.
```bash
curl -X POST https://{{domain}}/api/v3/tts/unidirectional/sse \
  -H "X-Api-Key: sk-your_token" \
  -H "X-Api-Resource-Id: seed-tts-2.0" \
  -H "Content-Type: application/json" \
  -d '{
    "user": { "uid": "demo_user" },
    "req_params": {
      "text": "안녕하세요, Doubao 음성 합성 2.0입니다.",
      "speaker": "zh_female_vv_uranus_bigtts",
      "audio_params": { "format": "mp3", "sample_rate": 24000, "speech_rate": 0 }
    }
  }'
```
* 공식 JSON 프레임 패스스루 (`code: 0/3000` Base64 `data`, `code: 20000000` 종료 및 `usage.text_words`).

---

## 4. 오디오 생성 1.0 (`seed-audio-1.0`)

대화·효과음·환경음 생성(≤120초). 업스트림 `original_duration` 초 단위 과금(`speech_rate` 무관).

### OpenAI 호환 (`POST /v1/audio/speech`)
```bash
curl -X POST https://{{domain}}/v1/audio/speech \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" -o scene.mp3 \
  -d '{
    "model": "seed-audio-1.0",
    "input": "화자A(부드러운 여성) 声音@音频1\n깊은 밤 빗속에서 화자A가 속삭인다: 드디어 도착했어.",
    "voice": "zh_female_vv_uranus_bigtts",
    "response_format": "mp3",
    "sample_rate": 44100,
    "speech_rate": 0, "loudness_rate": 0, "pitch_rate": 0
  }'
```
* 호환 참고: `voice` 선택, `image_url`(≤1)·`audio_urls`(≤3) 전달 가능(이미지와 음색/오디오 상호 배타, `400`).

### Volcengine 네이티브 (`POST /api/v3/tts/create`)
```bash
curl -X POST https://{{domain}}/api/v3/tts/create \
  -H "X-Api-Key: sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "seed-audio-1.0",
    "text_prompt": "화자A(부드러운 여성) 声音@音频1\n깊은 밤 빗속에서 화자A가 속삭인다: 드디어 도착했어.",
    "references": [{ "speaker": "zh_female_vv_uranus_bigtts" }],
    "audio_config": { "format": "mp3", "sample_rate": 44100, "speech_rate": 0, "loudness_rate": 0, "pitch_rate": 0 }
  }'
```

| 파라미터 | 필수 | 설명 |
| :--- | :--- | :--- |
| `model` | **예** | `seed-audio-1.0` (`X-Api-Resource-Id` 지원) |
| `text_prompt` | **예** | 프롬프트 (≤3000자); **`references`의 `speaker`/참조 오디오는 순서대로 `@音频1`–`@音频3` 인용 필수** |
| `references` | 아니요 | `{"speaker":"..."}`, `{"image_url":"..."}`(`image_bytes`, ≤1), `{"audio_url":"..."}`(`audio_data`, ≤3); **이미지와 `speaker`/오디오 상호 배타** (`400`) |
| `audio_config` | 아니요 | `format`(`mp3`/`wav`/`pcm`/`ogg_opus`), `sample_rate`(`ogg_opus` 고정 `48000`, `wav`/`pcm` 기본 `40000`, `mp3` 기본 `44100`), `speech_rate`/`loudness_rate`(`-50`–`100`), `pitch_rate`(`-12`–`12`) |

* 원본 JSON 패스스루 (`audio` Base64 및/또는 임시 `url`, `original_duration`, `duration`).

### 주의: `references`에 `@音频N` 필수 바인딩 (다중 화자)
`speaker`/참조 오디오를 넣고 `@音频N`을 누락하면 `55001309: audio generate internal error`가 발생합니다. 배열 순서대로 1:1 매핑하세요:
```json
{
  "model": "seed-audio-1.0",
  "text_prompt": "화자A(중저음 성인 남성) 声音@音频1, 화자B(허스키한 중년 남성) 声音@音频2\n빗소리와 진동음. 화자A가 묻는다: \"제안서 확인했나?\" 화자B가 답한다: \"확인 완료, 내일 진행 가능.\" 가벼운 발소리.",
  "references": [{ "speaker": "zh_male_example_speaker_1" }, { "speaker": "zh_male_example_speaker_2" }],
  "audio_config": { "format": "mp3", "sample_rate": 48000, "speech_rate": 0, "loudness_rate": 0, "pitch_rate": 0 }
}
```

---

## 5. 음색 빠른 참고

3.0과 1.0/2.0 음색은 비호환(복제 ID 지원). 아래 카탈로그에서 전체 음색을 검색·복사·미리듣기할 수 있습니다.

| 모델 | 인기 음색 |
| :--- | :--- |
| **TTS 3.0 중국어** | 团子 `multi_female_tuanzi_v3_uranus_bigtts` · 小天 `multi_male_taocheng_v3_uranus_bigtts` · 云舟 `multi_male_m191_v3_uranus_bigtts` |
| **TTS 3.0 방언/영어** | 광둥어 `multi_male_cantonesemalevoicedb_3_v3_uranus_bigtts` · 쓰촨어 `multi_female_sichuandialectfemalevoicedb_3_v3_uranus_bigtts` · Jamie `multi_male_jamie_v3_uranus_bigtts` |
| **TTS 2.0 / 오디오 1.0 / 1.5** | Vivi `zh_female_vv_uranus_bigtts` · 小何 `zh_female_xiaohe_uranus_bigtts` · 阿虎 `zh_male_wennuanahu_uranus_bigtts` · 小明 `zh_male_jieshuoxiaoming_uranus_bigtts` |

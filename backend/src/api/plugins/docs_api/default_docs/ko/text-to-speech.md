# 음성 합성 API (Text-to-Speech)

OpenAI 표준 호환 음성 합성 엔드포인트: `POST /v1/audio/speech`.

### 1. 음성 합성 엔드포인트
* **경로**: `/v1/audio/speech`
* **요청 메서드**: `POST`
* **인증 방식**: `Authorization: Bearer sk-your_token`

#### 요청 파라미터
| 파라미터 | 타입 | 필수 | 설명 |
| :--- | :--- | :--- | :--- |
| `model` | `string` | 예 | 음성 합성 모델명 (예: `tts-1`, `tts-1-hd`, `gpt-4o-mini-tts`. 플랫폼에 연동된 타사 오디오 모델 ID도 사용 가능) |
| `input` | `string` | 예 | 음성으로 변환할 텍스트 내용 (최대 길이는 모델 사양에 따름) |
| `voice` | `string` | 예 | 음색 식별자: OpenAI 표준 음색(`alloy`, `echo`, `fable`, `onyx`, `nova`, `shimmer`, `ash`, `coral`, `sage`) 또는 해당 모델의 음색 ID |
| `response_format` | `string` | 아니요 | 출력 오디오 형식: `mp3`(기본값), `opus`, `aac`, `flac`, `wav`, `pcm` |
| `speed` | `number` | 아니요 | 말하기 속도 배율 (OpenAI 표준 범위 `0.25`–`4.0`, 기본값 `1.0`) |
| `instructions` | `string` | 아니요 | 선택 사항. 자연어 스타일/감정 지시문 (`gpt-4o-mini-tts` 등 지원 모델 전용) |

#### 호출 예제
```bash
curl -X POST https://{{domain}}/v1/audio/speech \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -o output.mp3 \
  -d '{
    "model": "tts-1",
    "input": "안녕하세요, 통합 텍스트 음성 합성 서비스에 오신 것을 환영합니다.",
    "voice": "alloy",
    "response_format": "mp3",
    "speed": 1.0
  }'
```

> [!NOTE]
> 이 엔드포인트는 순수 바이너리 오디오 스트림(`Content-Type`은 `audio/mpeg` 또는 해당 형식의 MIME 타입)을 직접 반환하므로 바로 오디오 파일로 저장하여 재생할 수 있습니다.

> [!TIP]
> Doubao 오디오 모델(`doubao-seed-audio-1-5-261128` / `doubao-seed-tts-3.0` / `seed-tts-2.0` / `seed-audio-1.0`) 예제와 파라미터는 **[Doubao 음성 및 오디오]({{doc:volc-audio}})** 참고.
> Alibaba Qwen 오디오 모델(`qwen-audio-3.1-tts-flash` / `plus` / `next`) 예제와 파라미터는 **[Qwen 음성 합성 및 오디오]({{doc:qwen-audio}})** 참고.

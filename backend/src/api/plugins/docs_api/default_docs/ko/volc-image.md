# Seedream 이미지 생성

OpenAI 호환: `POST /v1/images/generations`. 네이티브 경로: `/api/v3/images/generations`. [Seedream 5.5 공식 문서](https://docs.volcengine.com/docs/ark/seedream-5-5?lang=zh) · [Image Generation API](https://www.volcengine.com/docs/82379/1541523)

> [!IMPORTANT]
> **핵심 모델 기능 차이**:
> * **Seedream 5.5 (`doubao-seedream-5-5-261028`)**【최신 플래그십】: **다회차 편집 일관성**, 텍스트/다중 참조 기반 **네이티브 RGBA 투명 이미지 생성**(최대 10장, 입력 투명 채널 불필요), **정밀 레이어 분해**(기본 1장 + 최대 **99**개 레이어, `layer_decomposition_options.max_images` 제어), **리치 텍스트 OCR**(`text_recognition: true`)을 대폭 강화했습니다. 기본값은 `output_format: "png"`, `background: "auto"`. **그룹 생성(`n > 1`), 웹 검색, 스트리밍 미지원**.
> * **Seedream 5.0 Flash (`doubao-seedream-5-0-flash-260915`)**【고속】 / **5.0 Pro (`doubao-seedream-5-0-pro-260628`)**: 단일 이미지, 인터랙티브 편집, 레이어 분해(기본 1 + 최대 16 레이어), 단일 투명 PNG 기반 배경 투명을 지원합니다. 기본값은 `output_format: "jpeg"`, `background: "opaque"`. **그룹 생성, OCR, 웹 검색, 스트리밍 미지원**.
> * **Seedream 5.0 Lite (`doubao-seedream-5-0-260128`) / 4.5 (`doubao-seedream-4-5-251128`)**【그룹 생성】: **그룹 생성(`n: 2~15`)**, 웹 검색(5.0 Lite 전용), 스트리밍 지원. 레이어 분해·투명 배경·OCR·인터랙티브 편집 미지원.

---

## 1. 요청 예시 (POST)

* **경로**: `https://{{domain}}/v1/images/generations`
* **인증**: `Authorization: Bearer sk-your_token`

### A. 텍스트로 단일 이미지 생성 (Seedream 5.5 / 5.0 Flash 권장)

`n`은 `1`이거나 생략해야 합니다. 최신 플래그십은 5.5, 초고속·가성비는 5.0 Flash를 권장합니다.

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "doubao-seedream-5-5-261028",
    "prompt": "붉은 전통 의상을 입고 홍등 아래서 새해 인사를 하는 시바견, 따뜻한 일러스트 스타일",
    "size": "2K",
    "watermark": false
  }'
```

### B. 그룹 이미지 생성 (5.0 Lite / 4.5 전용)

OpenAI 표준 `n`(2–15)을 전달하면 게이트웨이가 공식 `sequential_image_generation: "auto"` 및 `sequential_image_generation_options: {"max_images": n}`으로 자동 변환합니다. **5.5 / 5.0 Flash / 5.0 Pro는 그룹 생성을 지원하지 않습니다**.

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "doubao-seedream-5-0-260128",
    "prompt": "마법의 숲을 탐험하는 아기 고양이의 4컷 만화, 따뜻한 일러스트",
    "size": "2K",
    "n": 4,
    "watermark": false
  }'
```

### C. 이미지-투-이미지 / 다중 참조 및 다회차 일관 편집

5.5 / 5.0 Flash / 5.0 Pro는 1–10장 참조 이미지(단일 출력, `<bbox>x1 y1 x2 y2</bbox>` 좌표 편집 지원), 5.0 Lite / 4.5는 1–14장을 지원합니다. **Seedream 5.5는 연속 편집 일관성이 강화**되어 이전 회차 결과 URL을 `image`로 전달하고 RGB 이미지 + `background: "opaque"` 사용을 권장합니다.

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "doubao-seedream-5-5-261028",
    "prompt": "인물에게 빈티지 원형 선글라스를 씌워주세요. 얼굴 특징, 헤어스타일, 의상, 배경 및 구도는 유지하세요",
    "image": [
      "https://example.com/assets/portrait_round1.png"
    ],
    "size": "2K",
    "output_format": "png",
    "background": "opaque",
    "watermark": false
  }'
```

### D. 네이티브 RGBA 투명 배경 이미지 (`background: "transparent"`)

* **Seedream 5.5**: **텍스트 기반 직접 RGBA 생성**과 **최대 10장의 일반 참조 이미지 기반 RGBA 생성**(입력 투명 채널 불필요)을 모두 지원합니다.
* **Seedream 5.0 Flash / Pro**: 투명 채널이 있는 단일 PNG 입력의 img2img만 지원합니다.
* `background: "transparent"` 사용 시 `output_format`은 반드시 **`png`**여야 합니다(`jpeg` 시 오류 발생).

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "doubao-seedream-5-5-261028",
    "prompt": "투명 아크릴 스탠드, 크리스마스 콜라주 스타일, 얇은 흰색 테두리, 투명 배경",
    "size": "2K",
    "output_format": "png",
    "background": "transparent",
    "watermark": false
  }'
```

### E. 정밀 레이어 분해 및 리치 텍스트 OCR (`layer_decomposition`)

* **Seedream 5.5**: 1장 입력으로 **기본 이미지 1장(`z_index=0`) + 최대 99개 투명 PNG 레이어** 출력. `layer_decomposition_options.max_images`(`2–100`, 기본 `30`)로 최대 출력 수와 세밀도를 조절하며, `text_recognition: true`로 정형 텍스트 레이어의 리치 텍스트 OCR(내용·행 좌표·스타일)을 추출합니다.
* **Seedream 5.0 Flash / Pro**: 기본 1 + 최대 16 레이어까지 지원하며 `layer_decomposition_options` 및 OCR 미지원.
* 주의: 레이어 분해 시 **`background` 전달 금지**(오류 발생). `output_format`은 기본 이미지에만 적용되며 레이어는 항상 투명 PNG, 기본 `size`는 `auto`입니다.

```json
{
  "model": "doubao-seedream-5-5-261028",
  "prompt": "포스터의 제목 텍스트, 메인 일러스트, 장식 요소를 독립 레이어로 분해하고 배경을 자연스럽게 복원",
  "image": "https://example.com/poster.png",
  "layer_decomposition": true,
  "layer_decomposition_options": {
    "max_images": 30,
    "text_recognition": true
  },
  "size": "auto",
  "output_format": "png",
  "watermark": false
}
```

---

## 2. 전체 파라미터 사전

| 파라미터 | 타입 | 필수 | 기본값 | 설명 및 제약 |
| :--- | :--- | :--- | :--- | :--- |
| `model` | string | **예** | - | `doubao-seedream-5-5-261028`(최신), `doubao-seedream-5-0-flash-260915`(고속), `doubao-seedream-5-0-pro-260628`(5.0 Pro), `doubao-seedream-5-0-260128`(그룹/검색) |
| `prompt` | string | 조건부 | - | 프롬프트 또는 편집 지시(다국어 지원; 레이어 분해 시 생략 가능) |
| `image` / `image_urls` | string / array | 아니오 | - | 참조 URL 또는 소문자 Base64(`data:image/png;base64,...`). 5.5 / 5.0 Flash / Pro 생성: 1–10장(≤30 MB, 비율 `[1/16, 16]`, 총 픽셀 `[196, 6000×6000]`); 레이어 분해: `png/jpeg` 1장(총 픽셀 `[512×512, 6000×6000]`); Lite/4.5: 1–14장 |
| `size` / `resolution` | string | 아니오 | `"2K"`(분해 `"auto"`) | 혼용 불가: ① 프리셋: 5.5 / 5.0 Flash / Pro 생성 `1K`/`1.5K`/`2K`(분해는 `auto` 포함), Lite `2K`/`3K`/`4K`. ② 픽셀 `WxH`(생성 전용, 예 `"2880x1440"`): 총 픽셀 `[1280×720, 2048×2048×1.1025]`(`921600`–`4624220`), 비율 `[1/16, 16]` |
| `n` | integer | 아니오 | `1` | 생성 수량(1–15). `n > 1`은 공식 그룹 파라미터로 자동 변환. **5.0 Lite / 4.5만 `n > 1` 지원; 5.5 / 5.0 Flash / Pro는 `n=1` 전용** |
| `sequential_image_generation` | string | 아니오 | `"disabled"` | 공식 그룹 스위치: `"auto"` / `"disabled"`(Lite / 4.5 전용) |
| `sequential_image_generation_options` | object | 아니오 | - | 공식 그룹 옵션, 예 `{"max_images": 4}`(Lite / 4.5 전용) |
| `layer_decomposition` | boolean | 아니오 | `false` | `true` 레이어 분해 활성화 / `false` 일반 생성(5.5: 1 + ≤99; 5.0 Flash/Pro: ≤16 레이어) |
| `layer_decomposition_options` | object | 아니오 | - | **Seedream 5.5 전용**. `max_images`(integer `[2, 100]`, 기본 `30`, 기본 이미지 포함), `text_recognition`(boolean: `true` 활성화 / `false` 비활성화, 리치 텍스트 OCR, 기본 `false`) |
| `background` | string | 아니오 | 5.5:`"auto"`<br>5.0:`"opaque"` | 배경 투명 설정: `auto`(5.5 자동) / `transparent`(RGBA) / `opaque`(RGB). **이미지 생성 전용**(레이어 분해 시 오류); `transparent`는 `output_format: "png"` 필수 |
| `output_format` | string | 아니오 | 5.5:`"png"`<br>5.0:`"jpeg"` | 출력 포맷: `png` / `jpeg`(레이어 분해 시 기본 이미지에만 적용, 레이어는 투명 PNG 고정) |
| `response_format` | string | 아니오 | `"url"` | 반환 방식: `url`(24시간 유효) / `b64_json` |
| `watermark` | boolean | 아니오 | `true` | `true` 우측 하단 "AI 생성" 워터마크 추가 / `false` 미추가 |
| `web_search` | boolean | 아니오 | `false` | `true` 활성화 / `false` 비활성화(웹 검색; **5.0 Lite 전용**) |
| `stream` | boolean | 아니오 | `false` | `true` 스트리밍 출력 / `false` 일괄 반환(5.0 Lite / 4.5 전용) |
| `seed` | integer | 아니오 | - | 랜덤 시드 정수(미전달 시 랜덤, 동일 값 시 재현 가능) |

---

## 3. 응답 구조 및 리치 텍스트 OCR

* **일반 생성**: `data[].url`(24시간 유효) 또는 `data[].b64_json` 반환.
* **레이어 분해**: `z_index` 오름차순 배열(`z_index=0`은 복원된 기본 이미지, 나머지는 `bounding_box`의 `absolute` 절대 좌표 및 `normalized` `[0, 1000]` 정규화 좌표를 포함한 투명 PNG 레이어).
* **리치 텍스트 OCR (Seedream 5.5 전용)**: `layer_decomposition: true` 및 `text_recognition: true` 설정 시 **정형 텍스트 레이어**에 `data[].text_recognition`이 반환됩니다(기본·비텍스트·아트/손글씨 레이어 제외):
  * `text`: 레이어 전체 순수 텍스트(`\n` 구분);
  * `lines[]`: 행별 `bounding_box` 및 스타일 조각 `runs[]`;
  * `runs[].style`: 8개 근사 시각 속성(`similar_font_family`, `foreground_color` `#RRGGBB`, `bold`, `italic`, `underline`, `strikethrough`, `shadow`, `translucent`).

```json
{
  "size": "1166x899",
  "z_index": 6,
  "bounding_box": {
    "absolute": [1142, 528, 1474, 784],
    "normalized": [643, 529, 830, 786]
  },
  "text_recognition": {
    "text": "Presented By :\nAnna Katrina Marchesi",
    "lines": [
      {
        "bounding_box": {
          "absolute": [1196, 629, 1358, 658],
          "normalized": [673, 630, 765, 659]
        },
        "runs": [
          {
            "text": "Presented By :",
            "style": {
              "similar_font_family": "Helvetica Neue",
              "foreground_color": "#193366",
              "bold": true,
              "italic": false,
              "underline": false,
              "strikethrough": false,
              "shadow": false,
              "translucent": false
            }
          }
        ]
      }
    ]
  },
  "background": "transparent"
}
```

---

## 4. 모델 기능 비교표

| 기능 | Seedream 5.5 (최신) | Seedream 5.0 Flash (고속) | Seedream 5.0 Pro | Seedream 5.0 Lite | Seedream 4.5 |
| :--- | :---: | :---: | :---: | :---: | :---: |
| **Model ID** | `doubao-seedream-5-5-261028` | `doubao-seedream-5-0-flash-260915` | `doubao-seedream-5-0-pro-260628` | `doubao-seedream-5-0-260128` | `doubao-seedream-4-5-251128` |
| **포지셔닝** | **다회차 일관 / 텍스트 RGBA / 99 레이어+OCR** | 초고속 / 가성비 | 상업용 고화질 | 그룹 생성 / 웹 검색 | 클래식 안정판 |
| **단일 이미지** | ✅ 지원 | ✅ 지원 | ✅ 지원 | ✅ 지원 | ✅ 지원 |
| **그룹 생성 (`n > 1`)** | ❌ **미지원 (n=1)** | ❌ **미지원 (n=1)** | ❌ **미지원 (n=1)** | ✅ **최대 15장** | ✅ 최대 15장 |
| **참조 이미지 상한** | 1–10장 | 1–10장 | 1–10장 | 1–14장 | 1–14장 |
| **네이티브 RGBA (텍스트)** | ✅ **지원** | ❌ 미지원 | ❌ 미지원 | ❌ 미지원 | ❌ 미지원 |
| **네이티브 RGBA (이미지)** | ✅ **≤10장 (일반 입력 가능)** | ⚠️ 투명 PNG 1장 한정 | ⚠️ 투명 PNG 1장 한정 | ❌ 미지원 | ❌ 미지원 |
| **레이어 분해** | ✅ **기본 1 + ≤99 레이어** | ✅ 기본 1 + ≤16 레이어 | ✅ 기본 1 + ≤16 레이어 | ❌ 미지원 | ❌ 미지원 |
| **최대 장수 (`max_images`)** | ✅ **2–100 (기본 30)** | ❌ 미지원 | ❌ 미지원 | ❌ 미지원 | ❌ 미지원 |
| **리치 텍스트 OCR** | ✅ **정형 텍스트 레이어** | ❌ 미지원 | ❌ 미지원 | ❌ 미지원 | ❌ 미지원 |
| **인터랙티브 편집** | ✅ 지원 | ✅ 지원 | ✅ 지원 | ❌ 미지원 | ❌ 미지원 |
| **웹 검색 (`web_search`)** | ❌ 미지원 | ❌ 미지원 | ❌ 미지원 | ✅ **지원** | ❌ 미지원 |
| **스트리밍 (`stream`)** | ❌ 미지원 | ❌ 미지원 | ❌ 미지원 | ✅ 지원 | ✅ 지원 |
| **해상도** | `1K`/`1.5K`/`2K`(분해 `auto`) 또는 WxH | `1K`/`1.5K`/`2K`(분해 `auto`) 또는 WxH | `1K`/`1.5K`/`2K`(분해 `auto`) 또는 WxH | `2K`/`3K`/`4K` | `2K`/`4K` |
| **기본 포맷 / 기본 배경** | `png` / `auto` | `jpeg` / `opaque` | `jpeg` / `opaque` | `jpeg` / — | `jpeg` / — |

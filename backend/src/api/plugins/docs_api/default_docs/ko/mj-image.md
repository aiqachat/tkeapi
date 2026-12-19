# Midjourney 이미지 생성

OpenAI 호환: `POST /v1/images/generations`. [Midjourney 공식 매개변수 안내](https://docs.midjourney.com/hc/en-us/articles/32859204029709-Parameter-List)

> [!IMPORTANT]
> **연동 전 필독**:
> * **모델명 교체**: 문서 내 `MJ-v7`, `MJ-v8.1`, `MJ-v8.2`는 **예시 이름일 뿐**이므로, 실제 호출 시 플랫폼의 「모델 마켓플레이스 / 사용 가능한 모델 목록」에서 확인한 실제 모델 ID로 교체하세요.
> * **4장 고정 생성**: 단일 요청당 2×2 그리드 후보 이미지 URL **4장**(`data` 배열)을 고정으로 생성 및 반환하며, 요청당 생성 매수 커스터마이징은 지원하지 않습니다.
> * **프롬프트 기반 매개변수 지정**: 임의의 픽셀 해상도를 직접 지정할 수 없으며, 화면비(`--ar`), 화질(`--q`), 스타일/대상 참조(`--sref` / `--oref`) 등의 매개변수는 모두 `prompt` 텍스트 끝부분의 플래그 명령어로 제어합니다.

---

## 1. 이미지 생성 호출 예시 (POST)

* **요청 경로**: `https://{{domain}}/v1/images/generations`
* **요청 헤더**: `Authorization: Bearer sk-your_token`, `Content-Type: application/json`

### ① 텍스트 기반 이미지 생성
```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "MJ-v7",
    "prompt": "Futuristic cyberpunk city at night, neon lights, flying drones, rainy street --ar 16:9 --q 2"
  }'
```

### ② 이미지 기반 이미지 생성 (단일 이미지 참조)
요청당 1장의 기본 참조 이미지(JPEG/PNG/WEBP, ≤10MB)를 지원하며, `image` 필드로 전달하고 `--iw 0-3`(기본값 `1`)으로 참조 이미지 가중치를 조절할 수 있습니다:
```json
{
  "model": "MJ-v7",
  "image": "https://example.com/reference.png",
  "prompt": "예시 프롬프트 --ar 16:9 --iw 1.5"
}
```

### ③ 다중 이미지 참조 (피사체 / 구도 / 색감)
여러 이미지 URL을 `prompt` 맨 앞에 공백으로 구분하여 직접 배치하고, `--iw`와 함께 사용하여 참조 이미지가 결과에 미치는 영향 강도를 제어합니다:
```json
{
  "model": "MJ-v7",
  "prompt": "https://example.com/1.png https://example.com/2.png 두 사람이 춤추고 있다 --ar 16:9 --q 2 --iw 1.5"
}
```

### ④ 다중 스타일 참조 이미지 (`--sref`)
여러 이미지의 전반적인 스타일(색조, 붓터치, 카메라 앵글, 질감 등)을 계승할 때 사용합니다. 여러 URL은 공백으로 구분하며 `--sw`(`0`–`1000`, 기본값 `100`)로 스타일 참조 강도를 제어합니다:
```json
{
  "model": "MJ-v8.1",
  "prompt": "A luxury electric SUV driving through a futuristic smart city, cinematic advertising photography --ar 16:9 --q 2 --sref https://example.com/style_car_ad_01.jpg https://example.com/style_neon_city_02.jpg https://example.com/style_lighting_03.jpg --sw 300"
}
```

### ⑤ 캐릭터 / 사물 일관성 참조 (`--oref`, `MJ-v7` 전용)
인물, IP 캐릭터, 사물, 차량 등의 일관성을 유지할 때 사용합니다. `--oref`는 **단일** 참조 이미지 URL만 지원하며 `--ow`(`1`–`1000`, 기본값 `100`)로 일관성 강도를 조절합니다. `MJ-v7`에서만 지원되며 `MJ-v8.1` / `MJ-v8.2`에서는 `--cref`와 `--oref` 모두 지원되지 않습니다(`MJ-v7`에서 `--oref`는 `--q 4`와 호환되지 않음):
```json
{
  "model": "MJ-v7",
  "prompt": "A young female sci-fi explorer standing in a desert alien planet, wearing a white futuristic spacesuit, cinematic lighting, ultra detailed --ar 9:16 --q 2 --oref https://example.com/character_front.jpg --ow 100"
}
```

### ⑥ 콘텐츠 참조 이미지 + 스타일 참조 이미지 조합
`prompt` 시작 부분의 이미지 URL은 **콘텐츠/피사체 참조**(`--iw`로 강도 제어)로 동작하고, `--sref` 뒤의 이미지 URL은 **스타일 참조**(`--sw`로 강도 제어)로 동작합니다:
```json
{
  "model": "MJ-v7",
  "prompt": "https://example.com/product_reference_01.jpg https://example.com/product_reference_02.jpg A premium wireless headphone floating above a reflective black surface, commercial product photography, dramatic studio lighting --ar 1:1 --q 2 --iw 1.3 --sref https://example.com/style_luxury_ad_01.jpg https://example.com/style_black_gold_02.jpg --sw 250"
}
```

### ⑦ 옴니 레퍼런스 + 스타일 참조 이미지 조합 (`--oref` + `--sref`, `MJ-v7` 전용)
숏폼 드라마 캐릭터, 가상 인간, 애니메이션 캐릭터, 브랜드 모델 등의 일관성 있는 생성에 적합하며, `--oref`(단일 대상/캐릭터 참조 이미지 + `--ow`)와 `--sref`(다중 스타일 참조 이미지 + `--sw`)를 함께 사용할 수 있습니다(`MJ-v7` 전용):
```json
{
  "model": "MJ-v7",
  "prompt": "A handsome young male fantasy warrior walking through a burning battlefield, heroic pose, detailed armor, cinematic composition --ar 16:9 --q 2 --oref https://example.com/hero_face_01.jpg --ow 100 --sref https://example.com/style_epic_fantasy_01.jpg https://example.com/style_movie_color_02.jpg --sw 200"
}
```

---

## 2. 매개변수 및 기능 안내

### 2.1 요청 본문 필드
| 매개변수 | 타입 | 필수 | 설명 |
| :--- | :--- | :---: | :--- |
| `model` | `string` | **예** | 플랫폼 모델 ID (예: `MJ-v7`, `MJ-v8.1`, `MJ-v8.2`, 플랫폼의 실제 모델 목록 기준) |
| `prompt` | `string` | **예** | 프롬프트 및 공식 매개변수 접미사 (예: `--ar 16:9 --q 2`) |
| `image` | `string / array` | 아니오 | 단일 참조 이미지 URL 또는 Base64 (다중 이미지 참조, `--sref`, `--oref`(`MJ-v7` 전용)는 URL을 `prompt`에 직접 작성하세요) |

### 2.2 표준 화면비(`--ar`) 및 해상도 규칙
`--ar 가로:세로`(기약 정수비)로 화면 비율을 제어합니다(소수점 등 비표준 비율은 지원되지 않으며 입력 시 자동으로 근사 보정됨, 네이티브 최대 약 104만 픽셀):
* `1:1`(기본 정사각형, 프로필/아이콘): `1024×1024` (업스케일 후 `2048×2048`)
* `16:9`(가로형 배경화면/비디오): `1456×816` / `1024×576` (업스케일 후 `2048×1152`)
* `9:16`(모바일 세로형/세로 피드): `816×1456` / `576×1024` (업스케일 후 `1152×2048`)
* `3:2`(가로형 사진): `1344×896` / `1024×682` (업스케일 후 `2048×1364`)
* `2:3`(세로형 포스터): `682×1024` (업스케일 후 `1364×2048`)
* `4:3`: `1232×928`, `4:5`(일반 세로형): `819×1024` (업스케일 후 `1638×2048`), `21:9`(울트라와이드): `1024×432` (업스케일 후 `2048×864`)

### 2.3 프롬프트 매개변수 버전 지원 매트릭스
| 매개변수 | 설명 | `MJ-v7` | `MJ-v8.1` | `MJ-v8.2` |
| :--- | :--- | :---: | :---: | :---: |
| `--ar` | 화면 비율 (예: `--ar 16:9`) | ✅ | ✅ | ✅ |
| `--q` / `--quality` | 렌더링 품질 등급 | ✅ (`1,2,4`) | ✅ (`1,4`) | ✅ (`1,2,3,4`) |
| `--raw` / `--style raw` | Raw 모드, MJ 기본 미화 효과 약화 | ✅ | ✅ | ✅ |
| `--hd` | 네이티브 2K HD 렌더링 | ❌ | ✅ | ✅ |
| `--chaos` / `--c` | 결과 무작위성 및 다양성 (`0`–`100`) | ✅ | ✅ | ✅ |
| `--seed` | 이미지 재현을 위한 랜덤 시드 | ✅ | ✅ | ✅ |
| `--stylize` / `--s` | 스타일화 강도 (`0`–`1000`, 기본값 `250`) | ✅ | ✅ | ✅ |
| `--iw` | 참조 이미지 가중치 (기본값 `1`) | ✅ (`0`–`3`) | ✅ (`0`–`3`) | ✅ (`0`–`3`) |
| `--no` | 제외할 요소 지정 | ✅ | ✅ | ✅ |
| `--sref` | 스타일 참조 이미지 (`--sw 0-1000`과 함께 사용, 기본값 `100`) | ✅ | ✅ | ✅ |
| `--oref` | 옴니 레퍼런스 (사물 / 인물 일관성; `--ow 1-1000`, 기본값 `100`, 단일 이미지, `MJ-v7` 전용) | ✅ | ❌ | ❌ |
| `--cref` | 캐릭터 참조 (지원 종료, V6/Niji 6 구버전 전용 — V7은 `--oref` 사용, V8.1/V8.2는 Edit Model로 대체) | ❌ | ❌ | ❌ |
| `--stop` | 도중 렌더링 중지 | ✅ | ❌ | ❌ |
| `--tile` | 이음새 없는 타일링 패턴 | ✅ | ✅ | ✅ |
| `--exp` | 다이내믹 톤 강화 | ✅ | ✅ | ✅ |
| `--weird` | 초현실적 기괴함 정도 (`0`–`3000`) | ✅ | ✅ | ✅ |
| `--draft` | 드래프트(초안) 모드 | ✅ | ✅ (규칙 상이) | ✅ |
| `::` | 다중 프롬프트 구간별 가중치 부여 | ✅ | ❌ | ❌ |

---

## 3. 반환 결과 예시 (200 OK)

```json
{
  "created": 1719441600,
  "data": [
    { "url": "https://example.com/output/mj_1.png", "size": "1456x816" },
    { "url": "https://example.com/output/mj_2.png", "size": "1456x816" },
    { "url": "https://example.com/output/mj_3.png", "size": "1456x816" },
    { "url": "https://example.com/output/mj_4.png", "size": "1456x816" }
  ]
}
```

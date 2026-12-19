# Volcengine 3D 생성

OpenAI 호환: `POST /v1/3d/generations`, 네이티브 경로: `POST /api/v3/contents/generations/tasks`. [3D 생성 API](https://console.volcengine.com/ark/region:cn-beijing/docs/create-3d-generation-task-api)

## 기능 개요

| 기능 항목 | Seed3D | Hyper3D (영모) | Hitem3D (수미) |
| :--- | :--- | :--- | :--- |
| **Model ID** | `doubao-seed3d-2-0-260328` | `hyper3d-gen2-260112` | `hitem3d-2-0-251223` |
| **텍스트-투-3D** | ✗ (단일 이미지만) | ✓ (영문 Prompt만 지원) | ✗ (이미지 필수) |
| **단일 이미지-투-3D** | ✓ | ✓ | ✓ |
| **다중 이미지 / 멀티뷰 3D** | ✗ | ✓ | ✓ |
| **출력 파일 형식** | `glb`(기본) / `obj` / `usd` / `usdz` | `glb`(기본) / `obj` / `fbx` / `usdz` 등 | `1=obj`(기본) / `2=glb` / `3=stl` / `4=fbx` / `5=usdz` |
| **과금 방식** | `usage.completion_tokens` (실패/대기취소 환불) | 좌동 | 좌동 |

## 호출 시나리오 및 요청 예제

```http
POST https://{{domain}}/v1/3d/generations
Authorization: Bearer sk-your_token
Content-Type: application/json
```

### A. Seed3D 단일 이미지 3D 생성 (`doubao-seed3d-2-0-260328`)
> **안내**: 단일 이미지 입력만 지원하며 순수 텍스트나 다중 이미지는 지원하지 않습니다.

```json
{
  "model": "doubao-seed3d-2-0-260328",
  "images": ["https://example.com/object.png"],
  "file_format": "glb",
  "subdivision_level": "medium"
}
```

### B. Hyper3D 텍스트 / 이미지 3D 생성 (`hyper3d-gen2-260112`)
> **안내**: 영문 Prompt만 지원하며 `images` 추가로 단일/다중 이미지 입력 가능; OpenAI 호환 엔드포인트에서는 최상위 필드를 직접 전달하면 됩니다.

```json
{
  "model": "hyper3d-gen2-260112",
  "prompt": "A futuristic cybernetic robotic cat figurine, studio lighting",
  "material": "PBR",
  "mesh_mode": "Quad",
  "subdivision_level": "high",
  "file_format": "glb",
  "bbox_condition": [100, 100, 100],
  "hd_texture": true,
  "seed": 42
}
```

### C. Hitem3D 멀티뷰 3D 생성 (`hitem3d-2-0-251223`)
> **안내**: 단일 이미지 및 멀티뷰 지원; OpenAI 엔드포인트에서 최상위 필드를 바로 전달하며 `"glb"` 같은 형식 문자열은 정수 코드 `1..5`로 자동 변환됩니다.

```json
{
  "model": "hitem3d-2-0-251223",
  "images": [
    "https://example.com/front.png",
    "https://example.com/side.png",
    "https://example.com/back.png"
  ],
  "resolution": "1536",
  "face": 2000000,
  "request_type": 3,
  "file_format": "glb"
}
```

### D. Volcengine 네이티브 패스스루 (`/api/v3/contents/generations/tasks`)
```bash
curl -X POST https://{{domain}}/api/v3/contents/generations/tasks \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "doubao-seed3d-2-0-260328",
    "content": [
      { "type": "image_url", "image_url": { "url": "https://example.com/object.png" } }
    ],
    "file_format": "glb",
    "subdivision_level": "medium"
  }'
```
* **조회**: `GET /api/v3/contents/generations/tasks/{task_id}` · **취소**: `DELETE /api/v3/contents/generations/tasks/{task_id}` · **목록**: `GET /api/v3/contents/generations/tasks?page_num=1&page_size=20`

## 폴링 및 응답 예제

### OpenAI 호환 응답 (`GET /v1/3d/generations/{id}`)
```json
{
  "id": "cgt-20260401000000-abcde",
  "object": "3d.generation",
  "status": "completed",
  "created": 1775000000,
  "data": [{ "url": "https://example.com/output/model.zip" }],
  "usage": { "prompt_tokens": 0, "completion_tokens": 12000, "total_tokens": 12000 }
}
```

### Volcengine 네이티브 응답 (`GET /api/v3/contents/generations/tasks/{id}`)
```json
{
  "id": "cgt-20260401000000-abcde",
  "model": "doubao-seed3d-2-0-260328",
  "status": "succeeded",
  "content": { "file_url": "https://example.com/output/model.zip" },
  "usage": { "completion_tokens": 12000, "total_tokens": 12000 },
  "created_at": 1775000000,
  "updated_at": 1775000180
}
```
> 결과 파일 링크는 유효 기간이 있으므로 완료 후 즉시 다운로드하세요(객체 스토리지 지속성 활성화 시 영구 URL로 자동 전환됨).

## 전체 파라미터 사전

| 파라미터 | 타입 | 적용 | 설명 |
| :--- | :--- | :--- | :--- |
| `model` | `string` | 공통 | 필수, 모델 ID (커스텀 별칭 및 Ark `ep-xxx` 지원) |
| `prompt` | `string` | Hyper3D | 영문 프롬프트 |
| `images` / `image_urls` | `array` | 공통 | 참조 이미지 URL 또는 Base64 배열 (Seed3D 최대 1장, Hyper3D/Hitem3D 다중 가능) |
| `file_format` | `string \| integer` | 공통 | Seed3D: `glb`(기본)/`obj`/`usd`/`usdz`; Hyper3D: `glb`(기본) 등 (`fileformat`/`ff` 지원); Hitem3D: `1=obj`(기본)/`2=glb`/`3=stl`/`4=fbx`/`5=usdz` (문자열 자동 매핑) |
| `subdivision_level` | `string` | Seed3D / Hyper3D | 세분화 단계: `low` / `medium`(기본) / `high` (Hyper3D는 `subdivisionlevel`/`sl` 지원) |
| `seed` | `integer` | Hyper3D | 난수 시드 |
| `material` | `string` | Hyper3D | 재질 유형, 기본 `"PBR"` (`Shaded` / `All` 등) |
| `mesh_mode` | `string` | Hyper3D | 메시 형태, 기본 `"Quad"` (`Raw` 등) |
| `quality_override` | `number` | Hyper3D | 사용자 지정 폴리곤 수 상한 |
| `addons` | `string` | Hyper3D | 텍스처 강화 옵션 (예: `"HighPack"`) |
| `use_original_alpha` | `boolean` | Hyper3D | 알파 투명도 유지, 기본 `false` |
| `bbox_condition` | `integer[]` | Hyper3D | 바운딩 박스 조건, 예: `[100, 100, 100]` |
| `TAPose` | `boolean` | Hyper3D | 표준 A/T-포즈 리깅, 기본 `false` |
| `hd_texture` | `boolean` | Hyper3D | 고해상도(HD) 텍스처, 기본 `false` |
| `resolution` | `string` | Hitem3D | 해상도 등급, 기본 `"1536"` (`"512"`/`"1024"`/`"1536"`/`"1536pro"`) |
| `face` | `integer` | Hitem3D | 목표 면 수, 예: `2000000` |
| `request_type` | `integer` | Hitem3D | 생성 요청 타입, 기본 `3` |
| `multi_images_bit` | `string` | Hitem3D | 멀티뷰 방위 비트마스크 |
| `callback_url` | `string` | 공통 | 완료 웹훅 URL (공개 HTTPS 필수) |
| `content` | `array` | 네이티브 | 네이티브 `/api/v3/contents/generations/tasks` 멀티모달 배열 |

> OpenAI 호환 엔드포인트는 최상위 파라미터를 직접 전달하고, 네이티브 엔드포인트는 공식 규격에 따라 Hyper3D / Hitem3D 제어 항목을 `--<flag> <value>` 형식으로 `content.text`에 작성하세요.

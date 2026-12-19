# 3D Volcengine

Совместимость с OpenAI: `POST /v1/3d/generations`; нативный путь: `POST /api/v3/contents/generations/tasks`. [API генерации 3D](https://console.volcengine.com/ark/region:cn-beijing/docs/create-3d-generation-task-api)

## Обзор возможностей

| Параметр | Seed3D | Hyper3D | Hitem3D |
| :--- | :--- | :--- | :--- |
| **Model ID** | `doubao-seed3d-2-0-260328` | `hyper3d-gen2-260112` | `hitem3d-2-0-251223` |
| **Текст в 3D** | ✗ (только 1 фото) | ✓ (только английский Prompt) | ✗ (нужно фото) |
| **Одно фото в 3D** | ✓ | ✓ | ✓ |
| **Несколько фото / ракурсов** | ✗ | ✓ | ✓ |
| **Выходные форматы** | `glb` (по умолч.) / `obj` / `usd` / `usdz` | `glb` (по умолч.) / `obj` / `fbx` / `usdz` и др. | `1=obj` (по умолч.) / `2=glb` / `3=stl` / `4=fbx` / `5=usdz` |
| **Биллинг** | `usage.completion_tokens` (возврат при ошибке/отмене) | То же | То же |

## Сценарии и примеры запросов

```http
POST https://{{domain}}/v1/3d/generations
Authorization: Bearer sk-your_token
Content-Type: application/json
```

### A. Seed3D Одно фото в 3D (`doubao-seed3d-2-0-260328`)
> **Примечание**: Поддерживает только одно изображение; чистый текст и несколько изображений не поддерживаются.

```json
{
  "model": "doubao-seed3d-2-0-260328",
  "images": ["https://example.com/object.png"],
  "file_format": "glb",
  "subdivision_level": "medium"
}
```

### B. Hyper3D Текст / Фото в 3D (`hyper3d-gen2-260112`)
> **Примечание**: Только английский Prompt (можно добавить `images` для одного или нескольких фото); в OpenAI-эндпоинте передавайте поля в корне JSON.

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

### C. Hitem3D Многоракурсный 3D (`hitem3d-2-0-251223`)
> **Примечание**: Поддерживает одно фото и несколько ракурсов; передавайте поля в корне OpenAI-запроса, а строковые форматы вроде `"glb"` автоматически переводятся в коды `1..5`.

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

### D. Нативный проброс Volcengine (`/api/v3/contents/generations/tasks`)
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
* **Запрос**: `GET /api/v3/contents/generations/tasks/{task_id}` · **Отмена**: `DELETE /api/v3/contents/generations/tasks/{task_id}` · **Список**: `GET /api/v3/contents/generations/tasks?page_num=1&page_size=20`

## Примеры ответов при опросе

### Ответ в формате OpenAI (`GET /v1/3d/generations/{id}`)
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

### Нативный ответ Volcengine (`GET /api/v3/contents/generations/tasks/{id}`)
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
> Временные ссылки на результат имеют ограниченный срок действия — скачивайте файлы сразу после завершения (или включите объектное хранилище для постоянных URL).

## Полный справочник параметров

| Параметр | Тип | Применимо | Описание |
| :--- | :--- | :--- | :--- |
| `model` | `string` | Общий | Обязательно, ID модели (совместимо с алиасами и Ark `ep-xxx`) |
| `prompt` | `string` | Hyper3D | Промпт на английском языке |
| `images` / `image_urls` | `array` | Общий | URL изображений или Base64 (Seed3D — макс. 1, Hyper3D/Hitem3D — несколько) |
| `file_format` | `string \| integer` | Общий | Seed3D: `glb` (по умолч.)/`obj`/`usd`/`usdz`; Hyper3D: `glb` (по умолч.) и др. (прием `fileformat`/`ff`); Hitem3D: `1=obj` (по умолч.)/`2=glb`/`3=stl`/`4=fbx`/`5=usdz` (строки переводятся в коды) |
| `subdivision_level` | `string` | Seed3D / Hyper3D | Детализация: `low` / `medium` (по умолч.) / `high` (Hyper3D принимает `subdivisionlevel`/`sl`) |
| `seed` | `integer` | Hyper3D | Случайное зерно |
| `material` | `string` | Hyper3D | Тип материала, по умолч. `"PBR"` (`Shaded` / `All` и т. д.) |
| `mesh_mode` | `string` | Hyper3D | Топология сетки, по умолч. `"Quad"` (`Raw` и т. д.) |
| `quality_override` | `number` | Hyper3D | Пользовательский лимит полигонов |
| `addons` | `string` | Hyper3D | Опции улучшения текстур, напр. `"HighPack"` |
| `use_original_alpha` | `boolean` | Hyper3D | Сохранять альфа-прозрачность, по умолч. `false` |
| `bbox_condition` | `integer[]` | Hyper3D | Габаритный бокс, напр. `[100, 100, 100]` |
| `TAPose` | `boolean` | Hyper3D | Стандартная поза риггинга A/T-Pose, по умолч. `false` |
| `hd_texture` | `boolean` | Hyper3D | Текстуры высокого разрешения (HD), по умолч. `false` |
| `resolution` | `string` | Hitem3D | Разрешение, по умолч. `"1536"` (`"512"`/`"1024"`/`"1536"`/`"1536pro"`) |
| `face` | `integer` | Hitem3D | Целевое число граней, напр. `2000000` |
| `request_type` | `integer` | Hitem3D | Тип запроса генерации, по умолч. `3` |
| `multi_images_bit` | `string` | Hitem3D | Битовая маска ориентации нескольких видов |
| `callback_url` | `string` | Общий | URL вебхука завершения (обязателен публичный HTTPS) |
| `content` | `array` | Нативный | Нативный мультимодальный массив для `/api/v3/contents/generations/tasks` |

> На OpenAI-эндпоинте передавайте поля в корне JSON; на нативном эндпоинте указывайте опции Hyper3D / Hitem3D в `content.text` в формате `--<flag> <value>`.

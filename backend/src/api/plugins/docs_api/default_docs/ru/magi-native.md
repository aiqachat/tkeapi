# Нативный и Ark-совместимый протокол MAGI-2

Укажите Base URL этой платформы в клиенте Sand.ai или Ark SDK и подставьте API-ключ. [Документация Sand.ai](https://platform.sand.ai/docs/get-started)

### 1. Официальные эндпоинты
* **Нативная отправка Sand.ai**: `POST /v2/generations`
* **Нативный опрос Sand.ai**: `GET /v2/generations/{id}`
* **Ark-совместимая отправка**: `POST /compatible/ark/api/v3/contents/generations/tasks`
* **Ark-совместимый опрос**: `GET /compatible/ark/api/v3/contents/generations/tasks/{id}`
* **Заголовок авторизации**: `Authorization: Bearer sk-your_token_here`

### 2. Статусы и ограничения
* **Нативный (`/v2/generations/{id}`)**: `queued`, `processing`, `succeeded` (`output.videoUrl`), `failed`, `canceled`.
* **Ark (`/compatible/ark/.../{id}`)**: `queued`, `running`, `succeeded` (`content.video_url`), `failed`, `cancelled`, `expired`.
* **Ограничения**: фиксированное `1080p` (по эквивалентной площади пикселей ≈ `1920×1080`), `4`–`30` с или `-1` автовыбор, поддержка соотношения `adaptive`, аудио включено по умолчанию, `safetyIdentifier` / `safety_identifier` возвращается дословно при опросе, только публичные `https://` URL, без `watermark`.

### 3. Примеры

#### A. Нативный мультимодальный референс Sand.ai (`POST /v2/generations`)
```bash
curl -X POST https://{{domain}}/v2/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "magi-2",
    "parts": [
      { "type": "text", "text": "Танцовщица в алом шёлке танцует на мощёной улочке с фонарями под звуки гуциня" },
      { "type": "reference_image", "image": { "url": "https://example.com/dancer.png" } },
      { "type": "reference_audio", "audio": { "url": "https://example.com/guqin.mp3" } }
    ],
    "duration": 6,
    "aspectRatio": "16:9",
    "resolution": "1080p",
    "generateAudio": true
  }'
```

#### B. Начальный и конечный кадры (Ark-совместимый, `POST /compatible/ark/api/v3/contents/generations/tasks`)
```bash
curl -X POST https://{{domain}}/compatible/ark/api/v3/contents/generations/tasks \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "magi-2",
    "content": [
      { "type": "text", "text": "Утренний туман рассеивается, камера плавно скользит к солнечному горному озеру" },
      { "type": "image_url", "image_url": { "url": "https://example.com/start.png" }, "role": "first_frame" },
      { "type": "image_url", "image_url": { "url": "https://example.com/end.png" }, "role": "last_frame" }
    ],
    "duration": 5,
    "ratio": "16:9",
    "generate_audio": true
  }'
```

> [!TIP]
> В официальном Ark SDK укажите `base_url` = `https://{{domain}}/compatible/ark/api/v3`; опрашивайте через `GET /v2/generations/{id}` или `/compatible/ark/api/v3/contents/generations/tasks/{id}`. Полный список параметров см. в **[Видео MAGI-2]({{doc:magi-video}})**.

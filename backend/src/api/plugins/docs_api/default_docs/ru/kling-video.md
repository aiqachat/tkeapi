# Генерация видео Kling

Совместимость с OpenAI: `POST /v1/video/generations`. Нативные пути (3.0 / 4.0 / 4.5 / Omni): `POST /text-to-video/${model_id}`, `POST /image-to-video/${model_id}`, `POST /omni-video/${model_id}`, `POST /draft-to-video/${model_id}` (см. [Руководство по нативному протоколу Kling AI]({{doc:kling-ai}})).

* **Отправка**: `POST /v1/video/generations` или нативные маршруты `POST /text-to-video/${model_id}`, `POST /image-to-video/${model_id}`, `POST /omni-video/${model_id}`, `POST /draft-to-video/${model_id}`
* **Запрос статуса**: совместимые маршруты `GET /v1/video/generations/{task_id}` или `/v1/tasks/{task_id}`; нативный маршрут `GET /tasks?task_ids=${task_id}`

---

## 1. Примеры запросов на генерацию видео (POST)

* **HTTP Method**: `POST`
* **Путь запроса**: `https://{{domain}}/v1/video/generations`
* **Заголовок аутентификации**: `Authorization: Bearer sk-your_token`

### A. Классическая генерация видео по тексту
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-v3-omni",
    "prompt": "Дождливая ночь под неоновыми огнями оживлённого мегаполиса, пешеход с зонтом медленно идёт по мокрой улице с лужами, реалистичный кинематографичный стиль, игра света и теней",
    "negative_prompt": "размытый кадр, низкое качество, искажённые конечности, водяной знак",
    "resolution": "1080p",
    "ratio": "16:9",
    "duration": 5
  }'
```

### B. Классическая генерация видео по изображению (управление первым и последним кадрами)
Передайте 2 URL изображений: первое используется как начальный кадр, второе — как конечный, между ними генерируется плавный переход.
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-v3-omni",
    "prompt": "Плавный переход от улыбающегося человека на первом изображении к удивлённому выражению лица на втором, реалистичное и естественное движение",
    "images": [
      "https://example.com/smile_face.png",
      "https://example.com/surprised_face.png"
    ],
    "duration": 5
  }'
```

### C. Референс с объединением нескольких изображений (эксклюзивно для Kling-v3-omni)
`kling-v3-omni` поддерживает референс по нескольким изображениям. Для каждого изображения можно задать `role` в формате объекта (например, `first_frame`, `reference_image`).
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-v3-omni",
    "prompt": "Используя главную героиню с первого изображения и сцену винтажного кафе со второго изображения, сгенерируй сцену с плавным движением операторского крана",
    "images": [
      {
        "url": "https://example.com/character.png",
        "role": "first_frame"
      },
      {
        "url": "https://example.com/coffee_shop.png",
        "role": "reference_image"
      }
    ],
    "duration": 5
  }'
```

### D. Мультимодальная генерация с референсами изображения и видео (эксклюзивно для Kling-v3-omni)
Можно одновременно передавать в качестве референсов и изображения, и видео. Поле `role` (или эквивалентное `type`) позволяет точно указать назначение каждого изображения.
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-v3-omni",
    "prompt": "Используй человека с первого изображения как главного героя, в точности воспроизведи движения тайцзи из второго видео, плавная анимация, реалистичный стиль в HD-качестве",
    "images": [
      {
        "url": "https://example.com/my_character.png",
        "role": "reference_image"
      }
    ],
    "videos": [
      "https://example.com/taichi_motion.mp4"
    ],
    "duration": 5
  }'
```

### E. Kling 4.5 (`kling-4.5`)
Поддерживает текст, первый/крайние кадры, черновик `480p` и апскейл `1080p` (`4`–`45` с; без референсных изображений/видео/аудио):

* **Текст / Первый и последний кадры (`1080p`; без `images` для текста; 1 = первый кадр, 2 = первый и последний)**:
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-4.5",
    "prompt": "Sunset by the sea, slow camera push-in, cinematic look",
    "images": ["https://example.com/first.png", "https://example.com/last.png"],
    "resolution": "1080p",
    "ratio": "16:9",
    "duration": 5
  }'
```

* **Черновик `480p` и апскейл `1080p`** (`resolution: "480p"` автоматически включает `draft: true`, явный `draft: true` совместим; при апскейле передайте `draft_id` или `draft_task_id` с `id` задачи или `/tasks` `outputs[0].id`):
```bash
# 1) Создать черновик 480p (достаточно resolution: "480p")
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-4.5",
    "prompt": "Sunset by the sea, slow camera push-in",
    "resolution": "480p",
    "ratio": "16:9",
    "duration": 5
  }'

# 2) Апскейл черновика (draft_id) до 1080p (также поддерживается draft_task_id)
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-4.5",
    "draft_id": "video_task_xyz789",
    "resolution": "1080p"
  }'
```

---

## 2. Опрос результата задачи (GET)

* **Путь запроса**: `/v1/video/generations/{task_id}` или `/v1/tasks/{task_id}`
* **Пример вызова**:
```bash
curl -X GET https://{{domain}}/v1/video/generations/video_task_xyz789 \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. Полный справочник параметров

| Совместимый параметр OpenAI | Тип | Обязательный | По умолчанию | Описание и ограничения |
| :--- | :--- | :--- | :--- | :--- |
| `model` | `string` | **Да** | - | Имя модели генерации видео, например `kling-v3-omni`, `kling-4.5`. |
| `prompt` | `string` | **Да** | - | Описание движения в сцене, максимум 2000 символов. |
| `negative_prompt` | `string` | Нет | - | Негативный промпт для исключения нежелательных элементов кадра и артефактов качества. |
| `images` / `image_urls` | `array` | Нет | - | Массив URL или объектов `{url, role/type}` (1 = первый кадр, 2 = первый и последний). v3 поддерживает `first_frame` / `middle_frame` / `last_frame` / `refer_image`; `kling-4.5` только первый/последний кадры (без референсов). |
| `videos` | `array` | Нет | - | **(Эксклюзивно для v3-omni)** Массив URL или объектов референсных видео. |
| `resolution` | `string` | Нет | `"720p"` | Разрешение: v3 `"720p"`, `"1080p"`, `"4k"`; `kling-4.5` финал `"1080p"`, `"480p"` автоматически включает режим черновика. |
| `ratio` | `string` | Нет | `"16:9"` | Соотношение сторон: `"16:9"`, `"9:16"`, `"1:1"` (`kling-4.5` также `"21:9"`, `"4:3"`, `"3:4"`). |
| `duration` | `integer` | Нет | `5` | Длительность (целые секунды: v3 `3`–`15`, `kling-4.5` `4`–`45`). |
| `draft` | `boolean` | Нет | `false` | **(kling-4.5 опционально)** Автоматически включается при `"480p"`, явный `true` совместим; при апскейле не передавать. |
| `draft_id` / `draft_task_id` | `string` | Нет | - | **(kling-4.5)** ID черновика для апскейла в `1080p` (официальный `draft_id`, совместим `draft_task_id`; принимает `id` или `/tasks` `outputs[0].id`; не передавать `duration`, `ratio`, `draft`, `generate_audio`). |
| `generate_audio` | `boolean` | Нет | `false` | `true` генерировать звуковые эффекты / `false` без звука. |
| `camera_control` | `object` | Нет | - | Управление движением камеры. Может содержать `pan`, `tilt`, `zoom`, `roll` и т. д. |

---

## 4. Примеры ответа (200 OK)

* **Ответ на отправку задачи**:
```json
{
  "id": "video_task_xyz789",
  "task_id": "video_task_xyz789",
  "status": "pending",
  "message": "Task submitted successfully"
}
```

* **Ответ на запрос результата (завершено)**:
```json
{
  "id": "video_task_xyz789",
  "task_id": "video_task_xyz789",
  "status": "completed",
  "data": [
    {
      "url": "https://example.com/output/generated_video.mp4"
    }
  ]
}
```

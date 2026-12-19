# Генерация видео WAN

Совместимость с OpenAI: `POST /v1/video/generations`. Нативный путь: `/api/v1/services/aigc/video-generation/video-synthesis`. [API генерации видео](https://help.aliyun.com/zh/model-studio/wan3-video-generation-api-reference?spm=a2c4g.11186623.help-menu-2400256.d_2_3_1_0.204b56c3vDOeBa&scm=20140722.H_3049634._.OR_help-T_cn~zh-V_1)

- Отправка: `POST /v1/video/generations`
- Опрос: `GET /v1/video/generations/{task_id}` или `GET /v1/tasks/{task_id}`

> **Взаимоисключающие режимы**: Начальный/конечный кадры (`first_frame` / `last_frame`) и референсные материалы (`reference_*`, `file`, `link`) нельзя смешивать.

---

## 1. Интеграция в формате OpenAI (POST)

* **Путь**: `https://{{domain}}/v1/video/generations`
* **Аутентификация**: `Authorization: Bearer sk-your_token`

### A. Текст в видео (Text-to-Video)

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "wan3.0-video",
    "prompt": "Золотистый ретривер бежит среди золотых осенних листьев, кинематографическая замедленная съемка, солнечный свет пробивается сквозь лес",
    "resolution": "1080P",
    "ratio": "16:9",
    "duration": 5
  }'
```

### B. Изображение в видео (Первый кадр / Первый и последний кадры)

1 изображение -> первый кадр; 2 изображения -> первый и последний кадры. Также можно явно указать `{ "url", "role" }` (вместо `role` можно написать `type`).

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "wan3.0-video",
    "prompt": "Камера медленно наезжает, человек естественно поворачивается, свет и тени плавно меняются",
    "images": [
      { "url": "https://example.com/first.png", "role": "first_frame" },
      { "url": "https://example.com/last.png", "role": "last_frame" }
    ],
    "resolution": "720P",
    "duration": 5
  }'
```

### C. Генерация видео по нескольким изображениям

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "wan3.0-video",
    "prompt": "Используя внешность персонажа с первого изображения и уличную сцену со второго изображения, плавное сопровождение камерой, персонаж естественно идет",
    "images": [
      { "url": "https://example.com/character.png", "role": "reference_image" },
      { "url": "https://example.com/street.png", "role": "reference_image" }
    ],
    "resolution": "1080P",
    "ratio": "16:9",
    "duration": 5
  }'
```

### D. Мультимодальный референс: изображение + видео + аудио

Требуется минимум одно референсное изображение или одно референсное видео; **передача только аудио не поддерживается**.

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "wan3.0-video",
    "prompt": "Движения персонажа следуют за референсным видео, артикуляция губ совпадает с референсным аудио",
    "images": [
      { "url": "https://example.com/character.png", "role": "reference_image" }
    ],
    "videos": ["https://example.com/motion_ref.mp4"],
    "audios": ["https://example.com/voice_ref.mp3"],
    "resolution": "1080P",
    "duration": 5
  }'
```

### E. Референс по файлу / веб-ссылке

`files` и `links` — плоские поля расширения OpenAI; по умолчанию сопоставляются с ролями `file` и `link`.

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "wan3.0-video",
    "prompt": "Создать видеопрезентацию на основе референсного документа и содержимого страницы продукта",
    "files": ["https://example.com/brief.pdf"],
    "links": ["https://example.com/product-page"],
    "resolution": "1080P",
    "ratio": "16:9",
    "duration": 5
  }'
```

---

## 2. Результат опроса (GET)

```bash
curl -X GET https://{{domain}}/v1/video/generations/video_task_001 \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. Словарь параметров для OpenAI-совместимого режима

| Параметр | Тип | Обязательный | Описание |
| :--- | :--- | :---: | :--- |
| `model` | `string` | Да | Например, `wan3.0-video` |
| `prompt` | `string` | Да | Текстовое описание |
| `images` / `image_urls` | `array` | Нет | См. разделы «Форматы медиа» и таблицу ролей ниже |
| `videos` | `array` | Нет | Референсные видео; роль по умолчанию `reference_video` |
| `audios` | `array` | Нет | Референсное аудио; роль по умолчанию `reference_audio`; нельзя использовать как единственный референс |
| `files` | `array` | Нет | URL референсных файлов; роль по умолчанию `file` |
| `links` | `array` | Нет | URL референсных веб-страниц; роль по умолчанию `link` |
| `resolution` / `size` | `string` | Нет | Уровень чёткости: `480P` / `720P` / `1080P` (`size` приводится к верхнему регистру) |
| `ratio` | `string` | Нет | Соотношение сторон: `16:9` / `9:16` / `1:1` / `4:3` / `3:4` |
| `duration` | `integer` | Нет | Длительность (целые секунды, напр. `5`, `10`, по умолчанию `5`) |

**Форматы медиа** (применимо ко всем полям `images` / `videos` / `audios` / `files` / `links`):

- Простая строка URL: `"https://..."`
- Объект с ролью: `{ "url": "https://...", "role": "reference_image" }` (вместо `role` можно написать `type`)

**`role` по умолчанию для `images` по количеству** (если не указано явно):

| Количество | `role` по умолчанию |
| :--- | :--- |
| 1 | `first_frame` |
| 2 | `first_frame` + `last_frame` |
| 3+ | Все `reference_image` |

**Все значения `role`**:

| role | Исходное поле | Описание |
| :--- | :--- | :--- |
| `first_frame` | `images` / `image_urls` | Первый кадр |
| `last_frame` | `images` / `image_urls` | Последний кадр |
| `reference_image` | `images` / `image_urls` | Референсное изображение |
| `reference_video` | `videos` | Референсное видео (по умолчанию для Wan) |
| `reference_audio` | `audios` | Референсное аудио |
| `file` | `files` | Референсный файл |
| `link` | `links` | Референсная веб-страница |

---

## 4. Нативные маршруты Alibaba Bailian (кратко)

| Возможность | Путь |
| :--- | :--- |
| Отправка задачи генерации видео | `POST /api/v1/services/aigc/video-generation/video-synthesis` |
| Запрос статуса задачи | `GET /api/v1/tasks/{task_id}` |

Запросы, уже содержащие официальную структуру `input` / `parameters`, пробрасываются без изменений; для асинхронных задач требуется `X-DashScope-Async: enable`.

---

## 5. Примеры ответов

**Отправка**:

```json
{
  "id": "video_task_001",
  "task_id": "video_task_001",
  "status": "pending"
}
```

**Завершено**:

```json
{
  "id": "video_task_001",
  "status": "completed",
  "data": [{ "url": "https://example.com/output/wan_video.mp4" }]
}
```

При асинхронном опросе даже при HTTP 200 может возвращаться `"status": "failed"`; подробнее см. [Коды ошибок шлюза и устранение неполадок]({{error_codes_href}}).

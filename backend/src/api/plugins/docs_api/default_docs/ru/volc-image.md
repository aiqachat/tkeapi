# Генерация изображений Seedream

Совместимость с OpenAI: `POST /v1/images/generations`. Нативный путь: `/api/v3/images/generations`. [Официальная документация Seedream 5.5](https://docs.volcengine.com/docs/ark/seedream-5-5?lang=zh) · [Image Generation API](https://www.volcengine.com/docs/82379/1541523)

> [!IMPORTANT]
> **Ключевые различия моделей**:
> * **Seedream 5.5 (`doubao-seedream-5-5-261028`)** [Флагман]: Усиленная **согласованность многошагового редактирования**, **нативный прозрачный RGBA** в text-to-image и image-to-image (до 10 обычных референсов без альфа-канала), **детальное разложение на слои** (1 база + до **99** слоёв через `layer_decomposition_options.max_images`) и **Rich-Text OCR** (`text_recognition: true`). По умолчанию: `output_format: "png"`, `background: "auto"`. **Не поддерживает серии (`n > 1`), веб-поиск и стриминг**.
> * **Seedream 5.0 Flash (`doubao-seedream-5-0-flash-260915`)** [Быстрый] / **5.0 Pro (`doubao-seedream-5-0-pro-260628`)**: Одиночные изображения, интерактивное редактирование, слои (1 база + до 16 слоёв), прозрачный фон (только 1 RGBA PNG на входе). По умолчанию: `output_format: "jpeg"`, `background: "opaque"`. **Без серий, OCR, веб-поиска и стриминга**.
> * **Seedream 5.0 Lite (`doubao-seedream-5-0-260128`) / 4.5 (`doubao-seedream-4-5-251128`)** [Серии]: Поддерживает **серийную генерацию (`n: 2~15`)**, веб-поиск (только 5.0 Lite) и стриминг; без слоёв, RGBA и OCR.

---

## 1. Примеры запросов (POST)

* **Путь**: `https://{{domain}}/v1/images/generations`
* **Авторизация**: `Authorization: Bearer sk-your_token`

### A. Одиночное изображение (рекомендуется Seedream 5.5 / 5.0 Flash)

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "doubao-seedream-5-5-261028",
    "prompt": "Сиба-ину в красном праздничном наряде под красными фонарями, тёплая иллюстрация",
    "size": "2K",
    "watermark": false
  }'
```

### B. Серийная генерация (только 5.0 Lite / 4.5)

При передаче `n` (2–15) шлюз автоматически преобразует параметр в `sequential_image_generation: "auto"` и `sequential_image_generation_options: {"max_images": n}`. **Не поддерживается в 5.5 / 5.0 Flash / 5.0 Pro**.

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "doubao-seedream-5-0-260128",
    "prompt": "Четырёхкадровый комикс о котёнке в волшебном лесу, добрая иллюстрация",
    "size": "2K",
    "n": 4,
    "watermark": false
  }'
```

### C. Image-to-Image / Многошаговое согласованное редактирование

5.5 / 5.0 Flash / 5.0 Pro принимают 1–10 референсов (включая `<bbox>x1 y1 x2 y2</bbox>`); 5.0 Lite / 4.5 — 1–14. В **Seedream 5.5** для многораундового редактирования рекомендуется RGB-вход с `background: "opaque"`.

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "doubao-seedream-5-5-261028",
    "prompt": "Надень на персонажа круглые винтажные солнцезащитные очки, сохранив лицо, причёску, одежду, фон и композицию без изменений",
    "image": [
      "https://example.com/assets/portrait_round1.png"
    ],
    "size": "2K",
    "output_format": "png",
    "background": "opaque",
    "watermark": false
  }'
```

### D. Нативный прозрачный RGBA (`background: "transparent"`)

* **Seedream 5.5**: Поддерживает **text-to-RGBA** и **image-to-RGBA** (до 10 обычных референсов без альфа-канала).
* **Seedream 5.0 Flash / Pro**: Только 1 прозрачный PNG на входе.
* При `background: "transparent"` параметр `output_format` **обязательно должен быть `png`** (`jpeg` вызовет ошибку).

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "doubao-seedream-5-5-261028",
    "prompt": "Прозрачный акриловый стенд в рождественском стиле с тонкой белой обводкой, прозрачный фон",
    "size": "2K",
    "output_format": "png",
    "background": "transparent",
    "watermark": false
  }'
```

### E. Детальное разложение на слои и Rich-Text OCR (`layer_decomposition`)

* **Seedream 5.5**: 1 входное изображение → **1 базовое (`z_index=0`) + до 99 прозрачных PNG-слоёв**. Управляйте детализацией через `layer_decomposition_options.max_images` (`2–100`, по умолчанию `30`) и включайте `text_recognition: true` для OCR регулярных текстовых слоёв.
* **Seedream 5.0 Flash / Pro**: До 1 базы + 16 слоёв; `layer_decomposition_options` и OCR не поддерживаются.
* Важно: не передавайте `background` при разложении на слои (вызовет ошибку). `output_format` влияет только на базу, слои всегда PNG, `size` по умолчанию `auto`.

```json
{
  "model": "doubao-seedream-5-5-261028",
  "prompt": "Раздели заголовок, основную иллюстрацию и декоративные элементы на отдельные слои с восстановлением фона",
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

## 2. Справочник параметров

| Параметр | Тип | Обяз. | По умолчанию | Описание |
| :--- | :--- | :--- | :--- | :--- |
| `model` | string | **Да** | - | `doubao-seedream-5-5-261028`, `doubao-seedream-5-0-flash-260915`, `doubao-seedream-5-0-pro-260628`, `doubao-seedream-5-0-260128` |
| `prompt` | string | Условно | - | Описание или инструкция (необязательно для авто-разложения) |
| `image` / `image_urls` | string / array | Нет | - | URL или Base64 в нижнем регистре (`data:image/png;base64,...`). 5.5/5.0: 1–10 фото (≤30 МБ, `[196, 6000×6000]`); слои: 1 `png/jpeg` (`[512×512, 6000×6000]`); Lite/4.5: 1–14 |
| `size` / `resolution` | string | Нет | `"2K"` (`"auto"` слои) | Режим 1: `1K`/`1.5K`/`2K` (слои + `auto`; Lite `2K`/`3K`/`4K`). Режим 2 (только генерация): `ШxВ` в пикселях (`[921600, 4624220]`, соотношение `[1/16, 16]`) |
| `n` | integer | Нет | `1` | Количество (1–15). `n > 1` только для 5.0 Lite / 4.5 |
| `sequential_image_generation` | string | Нет | `"disabled"` | `"auto"` / `"disabled"` (только Lite / 4.5) |
| `sequential_image_generation_options` | object | Нет | - | Напр. `{"max_images": 4}` (только Lite / 4.5) |
| `layer_decomposition` | boolean | Нет | `false` | `true` разложение на слои / `false` обычная генерация (5.5: 1 база+≤99; 5.0 Flash/Pro: ≤16) |
| `layer_decomposition_options` | object | Нет | - | **Только Seedream 5.5**: `max_images` (integer, `[2, 100]`, по умолч. `30`, база+слои); `text_recognition` (boolean: `true` вкл. / `false` выкл. OCR текста, по умолч. `false`) |
| `background` | string | Нет | 5.5:`"auto"`<br>5.0:`"opaque"` | `auto` / `transparent` / `opaque`. **Только генерация** (ошибка при слоях); `transparent` требует `output_format: "png"` |
| `output_format` | string | Нет | 5.5:`"png"`<br>5.0:`"jpeg"` | `png` / `jpeg` (для слоёв задаёт формат только базы) |
| `response_format` | string | Нет | `"url"` | `url` (действует 24 ч) или `b64_json` |
| `watermark` | boolean | Нет | `true` | `true` водяной знак ИИ внизу справа / `false` без водяного знака |
| `web_search` | boolean | Нет | `false` | `true` включить / `false` отключить веб-поиск (**только 5.0 Lite**; не поддерживается в 5.5 / 5.0 Flash / Pro) |
| `stream` | boolean | Нет | `false` | `true` потоковый вывод / `false` полный ответ сразу (только 5.0 Lite / 4.5; не поддерживается в 5.5 / 5.0 Flash / Pro) |
| `seed` | integer | Нет | - | Целочисленный seed (не передавать — случайно; одинаковое значение воспроизводит результат) |

---

## 3. Структура ответа и Rich-Text OCR

* **Обычная генерация**: `data[].url` (хранится 24 ч) или `data[].b64_json`.
* **Разложение на слои**: Массив по возрастанию `z_index` (`0` — база, остальные — прозрачные PNG с `bounding_box.absolute` и `normalized` `[0, 1000]`).
* **Rich-Text OCR (только Seedream 5.5)**: Регулярные текстовые слои возвращают `data[].text_recognition` (`text`, `lines[].bounding_box`, `lines[].runs[]` с `text` и `style`: `similar_font_family`, `foreground_color`, `bold`, `italic`, `underline`, `strikethrough`, `shadow`, `translucent`).

---

## 4. Сравнение моделей

| Возможность | Seedream 5.5 (Новый) | Seedream 5.0 Flash | Seedream 5.0 Pro | Seedream 5.0 Lite | Seedream 4.5 |
| :--- | :---: | :---: | :---: | :---: | :---: |
| **Model ID** | `doubao-seedream-5-5-261028` | `doubao-seedream-5-0-flash-260915` | `doubao-seedream-5-0-pro-260628` | `doubao-seedream-5-0-260128` | `doubao-seedream-4-5-251128` |
| **Одиночное изображение** | ✅ | ✅ | ✅ | ✅ | ✅ |
| **Серия (`n > 1`)** | ❌ (n=1) | ❌ (n=1) | ❌ (n=1) | ✅ (≤15) | ✅ (≤15) |
| **Референсы** | 1–10 | 1–10 | 1–10 | 1–14 | 1–14 |
| **RGBA (Текст)** | ✅ | ❌ | ❌ | ❌ | ❌ |
| **RGBA (Изображение)** | ✅ (≤10 любых) | ⚠️ 1 RGBA PNG | ⚠️ 1 RGBA PNG | ❌ | ❌ |
| **Слои** | ✅ (1 + ≤99) | ✅ (1 + ≤16) | ✅ (1 + ≤16) | ❌ | ❌ |
| **Лимит слоёв (`max_images`)** | ✅ (2–100, умолч. 30) | ❌ | ❌ | ❌ | ❌ |
| **Rich-Text OCR** | ✅ | ❌ | ❌ | ❌ | ❌ |
| **Поиск / Стриминг** | ❌ / ❌ | ❌ / ❌ | ❌ / ❌ | ✅ / ✅ | ❌ / ✅ |
| **Формат / Фон по умолч.** | `png` / `auto` | `jpeg` / `opaque` | `jpeg` / `opaque` | `jpeg` / — | `jpeg` / — |

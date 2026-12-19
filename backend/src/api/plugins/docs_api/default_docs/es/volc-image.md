# Generación de Imágenes Seedream

Compatible con OpenAI: `POST /v1/images/generations`. Ruta nativa: `/api/v3/images/generations`. [Documentación oficial Seedream 5.5](https://docs.volcengine.com/docs/ark/seedream-5-5?lang=zh) · [Image Generation API](https://www.volcengine.com/docs/82379/1541523)

> [!IMPORTANT]
> **Diferencias clave entre modelos**:
> * **Seedream 5.5 (`doubao-seedream-5-5-261028`)** [Nuevo buque insignia]: Mejora la **consistencia en edición multirronda**, **RGBA nativo transparente** tanto en texto-a-imagen como en imagen-a-imagen (hasta 10 imágenes normales, sin canal alfa previo), **descomposición fina en capas** (1 base + hasta **99** capas con `layer_decomposition_options.max_images`) y **OCR enriquecido** (`text_recognition: true`). Valores por defecto: `output_format: "png"`, `background: "auto"`. **No admite generación en grupo (`n > 1`), búsqueda web ni streaming**.
> * **Seedream 5.0 Flash (`doubao-seedream-5-0-flash-260915`)** [Rápido] / **5.0 Pro (`doubao-seedream-5-0-pro-260628`)**: Imagen única, edición interactiva, descomposición en capas (1 base + hasta 16 capas) y fondo transparente (solo 1 PNG RGBA). Por defecto: `output_format: "jpeg"`, `background: "opaque"`. **Sin grupo, OCR, búsqueda web ni streaming**.
> * **Seedream 5.0 Lite (`doubao-seedream-5-0-260128`) / 4.5 (`doubao-seedream-4-5-251128`)** [Grupo]: Admite **generación en grupo (`n: 2~15`)**, búsqueda web (solo 5.0 Lite) y streaming; sin capas, RGBA ni OCR.

---

## 1. Ejemplos de solicitud (POST)

* **Ruta**: `https://{{domain}}/v1/images/generations`
* **Autenticación**: `Authorization: Bearer sk-your_token`

### A. Imagen única (Recomendado: Seedream 5.5 / 5.0 Flash)

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "doubao-seedream-5-5-261028",
    "prompt": "Un Shiba Inu con traje festivo rojo bajo linternas rojas celebrando el Año Nuevo, ilustración cálida",
    "size": "2K",
    "watermark": false
  }'
```

### B. Generación en grupo (solo 5.0 Lite / 4.5)

Al pasar `n` (2–15), el gateway lo convierte automáticamente a `sequential_image_generation: "auto"` y `sequential_image_generation_options: {"max_images": n}`. **No admitido en 5.5 / 5.0 Flash / 5.0 Pro**.

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "doubao-seedream-5-0-260128",
    "prompt": "Cómic de 4 viñetas de un gatito explorando un bosque mágico, ilustración cálida",
    "size": "2K",
    "n": 4,
    "watermark": false
  }'
```

### C. Imagen-a-imagen / Edición consistente multirronda

5.5 / 5.0 Flash / 5.0 Pro aceptan 1–10 referencias (incl. `<bbox>x1 y1 x2 y2</bbox>`); 5.0 Lite / 4.5 aceptan 1–14. En **Seedream 5.5**, usa imágenes RGB con `background: "opaque"` para máxima consistencia entre rondas.

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "doubao-seedream-5-5-261028",
    "prompt": "Añade gafas de sol redondas vintage al personaje manteniendo intactos el rostro, peinado, ropa, fondo y composición",
    "image": [
      "https://example.com/assets/portrait_round1.png"
    ],
    "size": "2K",
    "output_format": "png",
    "background": "opaque",
    "watermark": false
  }'
```

### D. Imagen RGBA transparente nativa (`background: "transparent"`)

* **Seedream 5.5**: Admite **texto-a-RGBA** e **imagen-a-RGBA** (hasta 10 referencias sin necesidad de transparencia previa).
* **Seedream 5.0 Flash / Pro**: Solo 1 PNG con transparencia.
* Con `background: "transparent"`, `output_format` debe ser **`png`** (`jpeg` devuelve error).

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "doubao-seedream-5-5-261028",
    "prompt": "Soporte acrílico transparente estilo collage navideño con borde blanco fino, fondo transparente",
    "size": "2K",
    "output_format": "png",
    "background": "transparent",
    "watermark": false
  }'
```

### E. Descomposición fina en capas y OCR enriquecido (`layer_decomposition`)

* **Seedream 5.5**: 1 imagen → **1 base (`z_index=0`) + hasta 99 capas PNG transparentes**. Configura `layer_decomposition_options.max_images` (`2–100`, defecto `30`) y `text_recognition: true` para OCR enriquecido en capas de texto regular.
* **Seedream 5.0 Flash / Pro**: Hasta 1 base + 16 capas; sin `layer_decomposition_options` ni OCR.
* Nota: No envíes `background` en descomposición de capas (genera error). `output_format` solo aplica a la base; las capas siempre son PNG transparentes y `size` por defecto es `auto`.

```json
{
  "model": "doubao-seedream-5-5-261028",
  "prompt": "Separa el título, la ilustración principal y los adornos en capas independientes y reconstruye la base",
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

## 2. Diccionario de parámetros

| Parámetro | Tipo | Obligatorio | Defecto | Descripción |
| :--- | :--- | :--- | :--- | :--- |
| `model` | string | **Sí** | - | `doubao-seedream-5-5-261028`, `doubao-seedream-5-0-flash-260915`, `doubao-seedream-5-0-pro-260628`, `doubao-seedream-5-0-260128` |
| `prompt` | string | Condicional | - | Descripción o instrucción de edición (opcional en descomposición automática) |
| `image` / `image_urls` | string / array | No | - | URL o Base64 en minúsculas (`data:image/png;base64,...`). 5.5/5.0: 1–10 imágenes (≤30 MB, `[196, 6000×6000]`); capas: 1 `png/jpeg` (`[512×512, 6000×6000]`); Lite/4.5: 1–14 |
| `size` / `resolution` | string | No | `"2K"` (`"auto"` capas) | Modo 1: `1K`/`1.5K`/`2K` (capas + `auto`; Lite `2K`/`3K`/`4K`). Modo 2 (solo generación): `Ancho x Alto` con píxeles totales `[921600, 4624220]` y relación `[1/16, 16]` |
| `n` | integer | No | `1` | Cantidad (1–15). `n > 1` solo en 5.0 Lite / 4.5 |
| `sequential_image_generation` | string | No | `"disabled"` | `"auto"` / `"disabled"` (solo Lite / 4.5) |
| `sequential_image_generation_options` | object | No | - | Ej. `{"max_images": 4}` (solo Lite / 4.5) |
| `layer_decomposition` | boolean | No | `false` | `true` activar descomposición en capas / `false` generación normal (5.5: 1 base + ≤99 capas; 5.0 Flash/Pro: ≤16 capas) |
| `layer_decomposition_options` | object | No | - | **Solo Seedream 5.5**: `max_images` (integer, `[2, 100]`, defecto `30`, incluye base y capas); `text_recognition` (boolean: `true` activar / `false` desactivar OCR enriquecido, defecto `false`) |
| `background` | string | No | 5.5:`"auto"`<br>5.0:`"opaque"` | `auto` / `transparent` / `opaque`. **Solo generación** (error en capas); `transparent` exige `output_format: "png"` |
| `output_format` | string | No | 5.5:`"png"`<br>5.0:`"jpeg"` | `png` / `jpeg` (en capas solo afecta a la base) |
| `response_format` | string | No | `"url"` | `url` (válido 24h) o `b64_json` |
| `watermark` | boolean | No | `true` | `true` marca de agua IA inferior derecha / `false` sin marca de agua |
| `web_search` | boolean | No | `false` | `true` activar / `false` desactivar búsqueda web (**solo 5.0 Lite**; no en 5.5 / 5.0 Flash / Pro) |
| `stream` | boolean | No | `false` | `true` streaming / `false` de una vez (solo 5.0 Lite / 4.5; no en 5.5 / 5.0 Flash / Pro) |
| `seed` | integer | No | - | Entero de semilla aleatoria (sin indicar = aleatorio, mismo valor reproducible) |

---

## 3. Respuesta y OCR enriquecido

* **Estándar**: `data[].url` (válida 24h) o `data[].b64_json`.
* **Capas**: Array ordenado por `z_index` (`0` = base; resto = PNG transparentes con `bounding_box.absolute` y `normalized` `[0, 1000]`).
* **OCR enriquecido (solo Seedream 5.5)**: En capas de texto regular devuelve `data[].text_recognition` con `text`, `lines[].bounding_box` y `lines[].runs[]` (`text` + `style`: `similar_font_family`, `foreground_color`, `bold`, `italic`, `underline`, `strikethrough`, `shadow`, `translucent`).

---

## 4. Matriz comparativa

| Capacidad | Seedream 5.5 (Nuevo) | Seedream 5.0 Flash | Seedream 5.0 Pro | Seedream 5.0 Lite | Seedream 4.5 |
| :--- | :---: | :---: | :---: | :---: | :---: |
| **Model ID** | `doubao-seedream-5-5-261028` | `doubao-seedream-5-0-flash-260915` | `doubao-seedream-5-0-pro-260628` | `doubao-seedream-5-0-260128` | `doubao-seedream-4-5-251128` |
| **Imagen única** | ✅ | ✅ | ✅ | ✅ | ✅ |
| **Grupo (`n > 1`)** | ❌ (n=1) | ❌ (n=1) | ❌ (n=1) | ✅ (≤15) | ✅ (≤15) |
| **Referencias** | 1–10 | 1–10 | 1–10 | 1–14 | 1–14 |
| **RGBA (Texto)** | ✅ | ❌ | ❌ | ❌ | ❌ |
| **RGBA (Imagen)** | ✅ (≤10 cualquiera) | ⚠️ 1 PNG RGBA | ⚠️ 1 PNG RGBA | ❌ | ❌ |
| **Capas** | ✅ (1 + ≤99) | ✅ (1 + ≤16) | ✅ (1 + ≤16) | ❌ | ❌ |
| **Máx. capas (`max_images`)** | ✅ (2–100, def. 30) | ❌ | ❌ | ❌ | ❌ |
| **OCR enriquecido** | ✅ | ❌ | ❌ | ❌ | ❌ |
| **Búsqueda / Streaming** | ❌ / ❌ | ❌ / ❌ | ❌ / ❌ | ✅ / ✅ | ❌ / ✅ |
| **Formato / Fondo por defecto** | `png` / `auto` | `jpeg` / `opaque` | `jpeg` / `opaque` | `jpeg` / — | `jpeg` / — |

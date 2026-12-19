# Generación de imágenes Gemini

Compatible con OpenAI: `POST /v1/images/generations`. Ruta nativa oficial: `POST /v1/models/{model}:generateContent` (compatible con `/v1beta/models/{model}:generateContent`). [API de generación de imágenes](https://ai.google.dev/gemini-api/docs/image-generation?hl=zh-cn)

---

## 1. Ejemplos de código para enviar tareas de generación de imágenes (POST)

* **HTTP Method**: `POST`
* **Ruta de solicitud**: `https://{{domain}}/v1/images/generations`
* **Encabezado de autenticación**: `Authorization: Bearer sk-your_token`

### A. Texto a imagen clásico (con control de proporción y resolución)

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gemini-3.1-flash-image-preview",
    "prompt": "Jardín japonés bañado por el sol con flores de cerezo cayendo, estanque cristalino, iluminación y sombras ultradetalladas, estilo anime de Makoto Shinkai",
    "ratio": "16:9",
    "resolution": "1k",
    "n": 1,
    "response_format": "url"
  }'
```

### B. Imagen a imagen (Image-to-Image) / Generación por imagen de referencia

El motor de imágenes de Gemini admite pasar una URL directa de imagen en línea o datos `data:image/png;base64,...` para realizar generación imagen a imagen o con múltiples imágenes de referencia.

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gemini-3.1-flash-image-preview",
    "prompt": "Haz que este gato luzca más de ciencia ficción en la escena, añade ojos mecánicos brillantes, estilo cyberpunk realista",
    "image": "https://example.com/assets/my_cat.png",
    "ratio": "1:1",
    "resolution": "1k",
    "response_format": "url"
  }'
```

### C. Generación con múltiples imágenes de referencia

Al pasar múltiples imágenes de referencia, utiliza el arreglo `image_urls` (o `image`). Ideal para combinar personaje + escena, estilo + sujeto y otras composiciones con múltiples recursos.

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gemini-3.1-flash-image-preview",
    "prompt": "Usa la apariencia del personaje de la imagen 1 y la escena de la cafetería de la imagen 2, estilo de ilustración unificado, luz natural cálida",
    "image_urls": [
      "https://example.com/character.png",
      "https://example.com/cafe_scene.png"
    ],
    "ratio": "16:9",
    "resolution": "1k",
    "n": 1,
    "response_format": "url"
  }'
```

También admite entradas mixtas en Base64 (combinables con URLs en un arreglo):

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gemini-3.1-flash-image-preview",
    "prompt": "Coloca a la persona de la imagen 1 en el fondo de la imagen 2, manteniendo coherentes la iluminación y las sombras",
    "image": [
      "https://example.com/person.png",
      "data:image/png;base64,iVBORw0KGgoAAAANSUhEUg..."
    ],
    "ratio": "1:1",
    "resolution": "1k"
  }'
```

### D. Generación de imágenes basada en búsqueda (Search Grounding)

Puedes habilitar la búsqueda web para asistir la generación de imágenes con información visual actualizada.

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gemini-3.1-flash-image-preview",
    "prompt": "Crea un diseño conceptual de un smartphone insignia de 2026 con pantalla transparente",
    "google_search": true,
    "google_image_search": true,
    "ratio": "16:9",
    "resolution": "1k"
  }'
```

### E. Generación de imágenes en formato nativo oficial de Gemini (POST /v1/models/{model}:generateContent)

Si tu aplicación cliente (como Google GenAI SDK, ComfyUI, plugins de flujo de trabajo, etc.) utiliza la estructura de solicitud nativa oficial de Google, realiza la llamada al endpoint oficial con la clave API de esta plataforma:

```bash
curl -X POST https://{{domain}}/v1/models/gemini-3-pro-image:generateContent \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "contents": [
      {
        "role": "user",
        "parts": [
          { "text": "Jardín japonés bañado por el sol con flores de cerezo cayendo, iluminación y sombras ultradetalladas, estilo anime de Makoto Shinkai" }
        ]
      }
    ],
    "generationConfig": {
      "imageConfig": {
        "aspectRatio": "16:9",
        "imageSize": "1K"
      },
      "responseModalities": [
        "IMAGE"
      ]
    }
  }'
```

---

## 2. Diccionario completo de parámetros

| Parámetro | Tipo | Obligatorio | Predeterminado | Descripción y restricciones |
| :--- | :--- | :--- | :--- | :--- |
| `model` | `string` | **Sí** | - | P. ej., `gemini-3.1-flash-image-preview`. |
| `prompt` | `string` | **Sí** | - | Prompt de descripción de la imagen. |
| `image` | `string / array` | No | - | URL o Base64 de imagen de referencia (única o arreglo). |
| `image_urls` | `array` | No | - | Arreglo de URLs de imágenes de referencia; alternativa a `image`, recomendada para múltiples imágenes. |
| `ratio` | `string` | No | `"1:1"` | Relación de aspecto: `"1:1"` / `"3:4"` / `"4:3"` / `"9:16"` / `"16:9"`. Tiene prioridad sobre `size`. |
| `resolution` | `string` | No | `"1k"` | Nivel de resolución: `"1k"` / `"2k"` / `"4k"`. Tiene prioridad sobre `size`. |
| `size` | `string` | No | - | Parámetro de compatibilidad: con dos puntos (p. ej., `"16:9"`) indica relación de aspecto; sin dos puntos (p. ej., `"1k"`) indica resolución. **No pases valores en píxeles como `"1024x1024"`**. |
| `response_format` | `string` | No | `"url"` | `"url"` o `"b64_json"`. |
| `n` | `integer` | No | `1` | Número de imágenes a generar. |
| `google_search` | `boolean` | No | `false` | `true` activar / `false` desactivar búsqueda web de Google. |
| `google_image_search` | `boolean` | No | `false` | `true` activar / `false` desactivar búsqueda de imágenes de apoyo. |

---

## 3. Ejemplo de respuesta (200 OK)

```json
{
  "created": 1719441600,
  "data": [
    {
      "url": "https://example.com/output/img_gemini_garden.png"
    }
  ]
}
```

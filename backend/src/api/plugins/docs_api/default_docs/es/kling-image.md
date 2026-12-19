# Generación de imágenes Kling

Compatible con OpenAI: `POST /v1/images/generations`. Rutas nativas: `/v1/images/generations`, `/v1/images/omni-image`.

---

## 1. Ejemplos de código para enviar tareas de generación de imágenes (POST)

* **HTTP Method**: `POST`
* **Ruta de solicitud**: `https://{{domain}}/v1/images/generations`
* **Encabezado de autenticación**: `Authorization: Bearer sk-your_token`

### A. Texto a imagen clásico (con control de proporción y prompt negativo)

Puedes controlar los resultados de generación especificando relación de aspecto, resolución y prompts negativos.

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-v3-omni",
    "prompt": "Calle urbana bulliciosa en una noche lluviosa con luces de neón reflejadas en el pavimento mojado, estilo de ciencia ficción realista, iluminación cinematográfica tenue, resolución 4K",
    "negative_prompt": "baja calidad, borroso, anatomía rota, distorsionado, feo",
    "ratio": "16:9",
    "resolution": "1k",
    "n": 1,
    "response_format": "url"
  }'
```

### B. Imagen a imagen y referencia de múltiples sujetos (Image-to-Image / Subject Image)

Pasa `image` / `image_urls` para realizar imagen a imagen o referencia de sujeto (1 imagen para imagen a imagen, varias para referencia de sujeto).
```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "kling-v3-omni",
    "prompt": "Redibuja el diseño del personaje de dibujos animados de la imagen 1 e intégralo en el fondo manteniendo la misma pose",
    "image_urls": [
      "https://example.com/assets/cartoon_char.png",
      "https://example.com/assets/background_scene.png"
    ],
    "ratio": "3:4",
    "n": 1
  }'
```

---

## 2. Diccionario completo de parámetros

| Parámetro | Tipo | Obligatorio | Predeterminado | Descripción y restricciones |
| :--- | :--- | :--- | :--- | :--- |
| `model` | `string` | **Sí** | - | Modelo de generación de imágenes, p. ej., `kling-v3-omni`. |
| `prompt` | `string` | **Sí** | - | Prompt de descripción de la imagen, hasta 2,000 caracteres. |
| `negative_prompt` | `string` | No | - | Prompt negativo. |
| `ratio` / `aspect_ratio` | `string` | No | `"1:1"` | Relación de aspecto. Opciones: `"1:1"`, `"16:9"`, `"9:16"`, `"4:3"`, `"3:4"`. |
| `resolution` / `size` | `string` | No | `"1k"` | Nivel de resolución: `"1k"` / `"2k"`. |
| `image` | `string / array` | No | - | URL de imagen de referencia (cadena o arreglo). |
| `image_urls` | `array` | No | - | Arreglo de URLs de imágenes de referencia. |
| `n` | `integer` | No | `1` | Número de imágenes a generar, normalmente `1`–`4`. |
| `watermark` | `boolean` | No | `false` | `true` con marca de agua / `false` sin marca de agua. |
| `response_format` | `string` | No | `"url"` | `"url"` o `"b64_json"`. |

---

## 3. Ejemplo de respuesta (200 OK)

```json
{
  "created": 1719441600,
  "data": [
    {
      "url": "https://example.com/output/img_kling_city.png"
    }
  ]
}
```

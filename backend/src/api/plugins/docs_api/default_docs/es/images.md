# API de generación y edición de imágenes

Endpoint de generación de imágenes compatible con OpenAI. Realiza la llamada siguiendo los parámetros y ejemplos siguientes.

### 1. Generación de imágenes (Image Generations)
* **Ruta**: `/v1/images/generations`
* **Método de solicitud**: `POST`

#### Descripción de parámetros principales de la solicitud
| Parámetro | Tipo | Obligatorio | Descripción |
| :--- | :--- | :--- | :--- |
| `model` | `string` | Sí | Nombre del modelo de generación de imágenes, p. ej., `gpt-image-2.5-flare` (OpenAI), `doubao-seedream-5-0-flash-260915` (Volcengine), `qwen-image-3.0-pro` (Alibaba Qwen) |
| `prompt` | `string` | Sí | Prompt de texto que describe la escena deseada |
| `n` | `integer` | No | Número de imágenes a generar (predeterminado `1`. Nota: Volcengine Seedream 5.0 Flash / Pro solo admiten imagen única `n=1`; para grupos de imágenes usa `seedream-5.0-lite` o 4.5) |
| `size` | `string` | No | Tamaño en píxeles (p. ej. `1024x1024`, `1536x1024`, `1024x1536`, `auto`), alternativa a `resolution` |
| `resolution` | `string` | No | Nivel de resolución: `1k` / `2k` / `4k` (según modelo), alternativa a `size` |
| `response_format` | `string` | No | `url` (predeterminado) o `b64_json`. El gateway se adapta automáticamente al upstream y devuelve URLs de imagen o datos Base64 según lo solicitado |
| `output_format` | `string` | No | Formato de imagen: `png` / `jpeg` / `webp` |
| `watermark` | `boolean` | No | `true` con marca de agua / `false` sin marca de agua (por defecto del modelo si se omite) |
| `web_search` | `boolean` | No | `true` activar / `false` desactivar búsqueda web (predeterminado `false`; efectivo en Volcengine/Gemini) |
| `ratio` | `string` | No | Relación de aspecto: `1:1` / `16:9` / `9:16` / `4:3` / `3:4` / `3:2` / `2:3` / `21:9` (efectivo en Gemini/Kling) |
| `image` | `string / array` | No | URL o arreglo de URLs de imagen de referencia para imagen a imagen (extensión del protocolo OpenAI; permite pasar enlaces de imágenes web, una o varias) |
| `image_urls` | `array` | No | Arreglo de URLs de imágenes de referencia para imagen a imagen. Úsalo al especificar múltiples imágenes de referencia; debe tener formato de arreglo |

> Para Alibaba Qwen Image (`qwen-image-3.0-pro`), consulta **[Generación de imágenes Qwen]({{doc:wan-image}})**.

#### Ejemplo de llamada de generación de imagen con Curl (texto a imagen)
```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-image-2.5-flare",
    "prompt": "Un gato astronauta flotando en el espacio, estilo cyberpunk realista",
    "size": "1024x1024",
    "n": 1
  }'
```

#### Ejemplo de respuesta (devuelve directamente la URL de la imagen)
```json
{
  "created": 1719441600,
  "data": [
    {
      "url": "https://example.com/output/img_abc123.png"
    }
  ]
}
```

### 2. Edición y repintado de imágenes (Image Edits)
* **Ruta**: `/v1/images/edits`
* **Método de solicitud**: `POST`

Admite pasar una imagen base (`Image`) y una máscara (`Mask`) junto con un prompt para borrado parcial y repintado. Compatible con las dos formas siguientes de envío de parámetros:

#### A. Modo JSON minimalista (envío directo de URL de imagen web)
Esta es una función adicional del gateway para simplificar el desarrollo. No necesitas gestionar complejas cargas de flujos de archivos multipart; puedes pasar directamente URLs de imágenes web en el payload JSON.
*Ejemplo de llamada:*
```bash
curl -X POST https://{{domain}}/v1/images/edits \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-image-2.5-flare",
    "image": "https://example.com/assets/base_image.png",
    "mask": "https://example.com/assets/mask_image.png",
    "prompt": "Añade un gorro de punto rojo en el área cubierta por la máscara manteniendo la iluminación y las sombras coherentes con el fondo",
    "size": "1024x1024",
    "n": 1
  }'
```

#### B. Modo estándar Form-Data de OpenAI (carga de archivo binario local)
Totalmente compatible con la especificación nativa oficial de OpenAI, adecuado para clientes que suben imágenes locales directamente.
*Ejemplo de llamada:*
```bash
curl -X POST https://{{domain}}/v1/images/edits \
  -H "Authorization: Bearer sk-your_token" \
  -F "model=gpt-image-2.5-flare" \
  -F "image=@/path/to/base_image.png" \
  -F "mask=@/path/to/mask_image.png" \
  -F "prompt=Añade un gorro de punto rojo en el área cubierta por la máscara manteniendo la iluminación y las sombras coherentes con el fondo" \
  -F "size=1024x1024" \
  -F "n=1"
```

### 3. Imagen a imagen (Image-to-Image) y generación con múltiples imágenes de referencia
Puedes pasar imágenes de referencia mediante `image` o `image_urls` para imagen a imagen / referencia multiimagen (`role` y `type` son equivalentes):

* **Imagen a imagen con una sola imagen** (pasando solo 1 imagen):
  Se utiliza como única imagen de referencia para generación imagen a imagen.
  *Ejemplo de llamada:*
  ```json
  {
    "model": "gpt-image-2.5-flare",
    "prompt": "Cambia el color del pelaje de este gato a amarillo dorado, estilo realista",
    "image": "https://example.com/assets/cat.png"
  }
  ```

* **Generación con múltiples imágenes / referencia de sujeto** (pasando varias imágenes):
  Se utiliza como referencia multiimagen / referencia de sujeto.
  *Ejemplo de llamada:*
  ```json
  {
    "model": "gpt-image-2.5-flare",
    "prompt": "Integra al personaje de la imagen 1 en la escena callejera cyberpunk de la imagen 2",
    "image_urls": [
      "https://example.com/character.png",
      "https://example.com/background.png"
    ]
  }
  ```

* **Declaración explícita del rol de imagen (opcional)**:
  Si deseas indicar con precisión el uso de cada imagen, puedes pasar los elementos como objetos con un campo `role` o su equivalente `type`:
  *Ejemplo de llamada:*
  ```json
  {
    "model": "gpt-image-2.5-flare",
    "prompt": "Redibuja la escena tomando como referencia al personaje de la imagen 1",
    "image_urls": [
      {
        "url": "https://example.com/character.png",
        "type": "reference_image"
      }
    ]
  }
  ```

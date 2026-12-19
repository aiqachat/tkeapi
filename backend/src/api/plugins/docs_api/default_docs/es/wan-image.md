# Generación de imágenes Qwen

Compatible con OpenAI: `POST /v1/images/generations`. Ruta nativa: `/api/v1/services/aigc/multimodal-generation/generation`. [API de generación de imágenes](https://help.aliyun.com/zh/model-studio/qwen-image-generation-and-editing-api-reference?spm=a2c4g.11186623.help-menu-2400256.d_2_2_0_0.4ef45598uDMl78)

> Consulta la "Lista de modelos abiertos" de la plataforma para ver los IDs exactos. En la ruta compatible con OpenAI utiliza **`prompt` + `image` / `image_urls`**; no se admiten `messages`, `style` ni `quality`.

---

## 1. Integración compatible con OpenAI (POST)

* **Ruta**: `https://{{domain}}/v1/images/generations`
* **Autenticación**: `Authorization: Bearer sk-your_token`

### A. Texto a imagen

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "qwen-image-3.0-pro",
    "prompt": "Paisaje nocturno de ciudad ciberpunk, reflejos de neón, fotorrealismo ultra nítido, composición cinematográfica",
    "size": "1024*1024",
    "n": 1,
    "response_format": "url"
  }'
```

### B. Referencia de imagen única / Imagen a imagen

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "qwen-image-3.0-pro",
    "prompt": "El personaje de la imagen de referencia de pie junto a la ventana de una biblioteca mirando a lo lejos, iluminación natural cinematográfica",
    "image": "https://example.com/assets/character_face.jpg",
    "size": "1024*1024",
    "n": 1
  }'
```

### C. Generación con múltiples imágenes de referencia

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "qwen-image-3.0-pro",
    "prompt": "Combinar la apariencia del personaje de la imagen 1 con la atmósfera de la imagen 2, estilo de ilustración unificado, luz natural cálida",
    "image_urls": [
      "https://example.com/character.png",
      "https://example.com/scene.png"
    ],
    "size": "1280*720",
    "n": 2
  }'
```

### D. Prompt negativo

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "qwen-image-3.0-pro",
    "prompt": "Paisaje nocturno de ciudad ciberpunk, reflejos de neón, fotorrealismo ultra nítido",
    "negative_prompt": "borroso, baja calidad, deformado, marca de agua",
    "size": "1024*1024",
    "n": 1
  }'
```

---

## 2. Diccionario de parámetros compatible con OpenAI

| Parámetro | Tipo | Obligatorio | Descripción |
| :--- | :--- | :---: | :--- |
| `model` | `string` | Sí | P. ej., `qwen-image-3.0-pro` |
| `prompt` | `string` | Sí | Descripción visual |
| `negative_prompt` | `string` | No | Prompt negativo |
| `image` | `string / array` | No | URL de imagen de referencia; cadena única o arreglo de URLs |
| `image_urls` | `array` | No | Arreglo de URLs para referencia múltiple (equivalente al arreglo `image`; usa cualquiera de los dos) |
| `size` | `string` | No | P. ej., `1024*1024`, `1280*720`; `1024x1024` se convierte automáticamente a `*` |
| `n` | `integer` | No | Cantidad de imágenes a generar; por defecto `1` |
| `response_format` | `string` | No | `url` (por defecto, enlace de imagen) o `b64_json` (codificación Base64) |

---

## 3. Rutas nativas de Alibaba Bailian (resumen)

| Capacidad | Ruta |
| :--- | :--- |
| Envío de imagen | `POST /api/v1/services/aigc/multimodal-generation/generation` |
| Consulta asíncrona | `GET /api/v1/tasks/{task_id}` |

Las cargas útiles que ya incluyan la estructura oficial `input` / `parameters` se transmiten sin alteraciones; las tareas asíncronas requieren la cabecera `X-DashScope-Async: enable`.

---

## 4. Ejemplo de respuesta (200 OK)

```json
{
  "created": 1719441600,
  "data": [
    { "url": "https://example.com/output/qwen_img_1.png" },
    { "url": "https://example.com/output/qwen_img_2.png" }
  ]
}
```

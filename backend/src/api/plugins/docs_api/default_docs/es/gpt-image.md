# Generación de imágenes GPT

Los ejemplos de llamada en esta guía siguen la **especificación oficial de OpenAI Images**. Los endpoints y parámetros son **100 % compatibles** con la especificación oficial de OpenAI: puedes invocarlos directamente con los SDK oficiales de OpenAI (como las librerías `openai` de Python / Node.js) o con parámetros nativos, o aprovechar las extensiones mejoradas de la plataforma (como pasar directamente URLs de imágenes web o arreglos de referencia de múltiples imágenes) para integrarte rápidamente sin cambiar la lógica de negocio existente.

Referencias oficiales: [API de generación de imágenes (Generate)](https://developers.openai.com/api/reference/resources/images/methods/generate?site_locale=en), [API de edición de imágenes (Edit)](https://developers.openai.com/api/reference/resources/images/methods/edit?site_locale=en).

---

## 1. Dirección base de llamada (Endpoint)

* **Texto a imagen (Generations)**: `POST https://{{domain}}/v1/images/generations`
* **Edición y repintado de imágenes (Edits)**: `POST https://{{domain}}/v1/images/edits`
* **Autenticación**: `Authorization: Bearer sk-your_token`
* **Formato de solicitud**: `application/json` (recomendado, admite paso directo de URLs de imágenes web) o `multipart/form-data` (carga directa oficial de archivos binarios)

---

## 2. Modelos recomendados (Models)

| ID del modelo | Características y posicionamiento | Escenarios recomendados |
| :--- | :--- | :--- |
| `gpt-image-2.5-flare` | **Modelo principal recomendado**. Máxima velocidad, menor costo, calidad de imagen fina y excelente seguimiento de instrucciones | Opción predeterminada para producción, ideal para generación de alta concurrencia, gráficos cotidianos y aplicaciones interactivas |
| `gpt-image-2.5-sunburst` | **Modelo insignia de alta fidelidad**. Capacidad de cómputo máxima, detalles exquisitos y renderizado de escenas complejas al más alto nivel | Diseño visual comercial, impresión de carteles, escenas complejas y requisitos estrictos de microtexturas |
| `gpt-image-2` | Modelo base clásico de generación anterior con buena compatibilidad hacia atrás | Flujos de trabajo heredados y compatibilidad con sistemas de negocio anteriores |

---

## 3. Guía rápida de resoluciones estándar (Size & Aspect Ratio)

Los endpoints admiten proporciones oficiales preestablecidas y dimensiones personalizadas. Los desarrolladores pueden usar directamente las resoluciones estándar siguientes (sin calcular múltiplos manualmente):

| Tipo de composición | Relación de aspecto | 1K Estándar (Predeterminado) | 2K Alta definición | 4K Ultra HD (Calidad máxima) | Casos de uso típicos |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **Cuadrado** | `1:1` | `1024x1024` | `2048x2048` | `2880x2880` | Avatares, imágenes principales de producto, diseño cuadrado |
| **Panorámico / Video** | `16:9` | `1280x720` | `2048x1152` | `3840x2160` | Fondos de pantalla de escritorio, miniaturas de video horizontal, presentaciones |
| **Vertical móvil / Póster** | `9:16` | `720x1280` | `1152x2048` | `2160x3840` | Fondos de pantalla móvil, portadas de videos cortos, pósteres verticales |
| **Horizontal estándar** | `4:3` | `1024x768` | `2048x1536` | `3264x2448` | Pantallas de tableta, monitores tradicionales |
| **Vertical estándar** | `3:4` | `768x1024` | `1536x2048` | `2448x3264` | Páginas de detalle de comercio electrónico, tarjetas para redes sociales |
| **Fotografía horizontal** | `3:2` | `1536x1024` | `2048x1360` | `3504x2336` | Fotografía profesional DSLR, diseños editoriales a doble página |
| **Fotografía vertical** | `2:3` | `1024x1536` | `1360x2048` | `2336x3504` | Fotografía de retrato, portadas de libros |
| **Ultra panorámico cinematográfico** | `21:9` | `1344x576` | `2016x864` | `3840x1648` | Banners cinematográficos, fondos de pantalla ultrapanorámicos |
| **Adaptativo** | `auto` | El modelo infiere automáticamente el tamaño óptimo según la semántica del prompt | - | Creación general libre |

> [!TIP]
> **Reglas para resolución personalizada**: Se admite cualquier cadena `WIDTHxHEIGHT` (p. ej., `1536x864`), siempre que cumpla:
> 1. **Múltiplos de 16**: Tanto el ancho como el alto deben ser múltiplos enteros de 16;
> 2. **Límite de relación de aspecto**: La proporción entre el lado largo y el corto debe estar entre `1:3` y `3:1` (es decir, `0.33 <= W/H <= 3.0`);
> 3. **Rango total de píxeles**: El total de píxeles debe encontrarse en `[655,360, 8,294,400]`, con un máximo de `3840` por lado (las resoluciones 4K superiores a `2560x1440` requieren algo más de tiempo de cómputo).

---

## 4. Descripción de parámetros principales de la solicitud

| Parámetro | Tipo | Obligatorio | Predeterminado | Descripción detallada y valores recomendados |
| :--- | :--- | :--- | :--- | :--- |
| `model` | `string` | **Sí** | - | Identificador del modelo; recomendados: `gpt-image-2.5-flare`, `gpt-image-2.5-sunburst` (versión anterior: `gpt-image-2`) |
| `prompt` | `string` | **Sí** | - | Descripción textual del contenido de la imagen, estilo artístico visual, composición y detalles del entorno (hasta ~32,000 caracteres) |
| `size` | `string` | No | `auto` | Resolución de salida; puedes pasar valores preestablecidos de la tabla anterior (p. ej., `1024x1024`, `3840x2160`) o dimensiones personalizadas válidas |
| `quality` | `string` | No | `auto` | **Nivel de calidad de renderizado**:<br>• `auto`: selección adaptativa inteligente (predeterminado);<br>• `low`: bajo consumo y ultrarrápido, ideal para bocetos conceptuales y validación rápida;<br>• `medium`: equilibrado para interacción diaria;<br>• `high`: nivel recomendado para producción, con detalles ricos y naturales;<br>• `xhigh` / `max`: **calidad máxima exclusiva de GPT-Image-2.5**, fotorrealismo supremo, microiluminación, pelaje y texturas complejas ideales para impresión comercial. |
| `background` | `string` | No | `auto` | **Control de transparencia de fondo**:<br>• `auto`: detección automática (predeterminado);<br>• `transparent`: **genera imagen con fondo transparente** (sujeto aislado sin recorte manual), **debe combinarse con `output_format="png"` o `"webp"`**;<br>• `opaque`: fuerza una escena con fondo opaco. |
| `output_format` | `string` | No | `png` | **Formato de codificación de imagen**: `png` (sin pérdida/admite transparencia), `webp` (alta compresión moderna/admite transparencia), `jpeg` (con pérdida estándar/sin transparencia) |
| `output_compression` | `integer` | No | `100` | **Nivel de compresión de imagen**: `0` ~ `100`, solo efectivo para `webp` o `jpeg`; valores más bajos producen archivos más ligeros |
| `moderation` | `string` | No | `auto` | **Política de moderación de contenido**: `auto` (filtro de seguridad estándar oficial) o `low` (relaja el filtrado para reducir falsos positivos en creaciones artísticas específicas o anatomía médica) |
| `n` | `integer` | No | `1` | Número de imágenes generadas por solicitud (`1` ~ `10`) |
| `response_format` | `string` | No | `url` | **Formato de respuesta**: `url` (enlace de imagen alojado por el gateway) o `b64_json` (datos codificados en Base64). El gateway se adapta automáticamente al upstream y devuelve URL o Base64 según este parámetro |
| `image` | `file / string / array` | No | - | **Solo para `/v1/images/edits`**: Imagen base y de referencia para edición. **Admite una o varias imágenes** (hasta 16):<br>• **Una imagen**: pasa una cadena con la URL de la imagen o un único archivo Form-Data;<br>• **Múltiples imágenes**: pasa un arreglo de URLs de imágenes (p. ej., `["https://...", "https://..."]`) o especifica varias veces `-F "image=@file1" -F "image=@file2"`;<br>• Alias compatibles: también acepta arreglos `images` o `image_urls`. |
| `mask` | `file / string` | No | - | **Solo para `/v1/images/edits`**: Máscara de edición. Debe ser un PNG con canal alfa donde las áreas transparentes (Alpha=0) indican las zonas a repintar |

---

## 5. Escenarios prácticos de texto a imagen (Text-to-Image)

### A. Integración rápida habitual (llamada mínima)

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-image-2.5-flare",
    "prompt": "Un astronauta minimalista de pie sobre la superficie roja de Marte, con un impresionante fondo cósmico de estrellas y la Vía Láctea",
    "size": "1024x1024",
    "quality": "high",
    "n": 1
  }'
```

### B. Generación de fondo de pantalla Ultra HD 4K (16:9 + calidad máxima max)

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-image-2.5-sunburst",
    "prompt": "Megaciudad cyberpunk futurista en una noche lluviosa, reflejos de luces de neón sobre el asfalto mojado, dirigibles entre rascacielos, textura ultradetallada en ultra alta resolución",
    "size": "3840x2160",
    "quality": "max",
    "output_format": "png",
    "n": 1
  }'
```

### C. Sujeto aislado con fondo completamente transparente (Transparent Background)

```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-image-2.5-flare",
    "prompt": "Un icono de carpeta de vidrio esmerilado en 3D, diseño minimalista limpio, bordes nítidos, fondo completamente transparente, aislado sin sombras ni impurezas",
    "size": "1024x1024",
    "background": "transparent",
    "output_format": "png"
  }'
```

---

## 6. Edición de imágenes y repintado parcial completo (Image Edits)

Admite tanto envío directo de URLs de imágenes web en JSON (sin descargar archivos localmente) como carga directa de archivos binarios mediante Form-Data oficial.

### A. Edición JSON de una o varias imágenes (paso directo de URLs, hasta 16 imágenes)

Para una sola imagen pasa una cadena URL; para múltiples imágenes pasa un arreglo de URLs para fusión multiimagen y transferencia de estilo:

```bash
curl -X POST https://{{domain}}/v1/images/edits \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-image-2.5-flare",
    "image": [
      "https://example.com/assets/character.png",
      "https://example.com/assets/cyberpunk_style.png"
    ],
    "prompt": "Mantén idénticos los rasgos faciales y características del personaje e intégralo en el estilo cyberpunk futurista y el atuendo de la segunda imagen",
    "size": "1024x1024",
    "quality": "high",
    "n": 1
  }'
```

### B. Repintado parcial con máscara (Mask Inpainting)

Especifica una imagen de máscara transparente mediante `mask`; la zona del canal transparente (Alpha=0) será la región reemplazada y repintada:

```bash
curl -X POST https://{{domain}}/v1/images/edits \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-image-2.5-flare",
    "image": "https://example.com/assets/my_avatar.png",
    "mask": "https://example.com/assets/mask_face.png",
    "prompt": "Añade unas geniales gafas de sol de aviador reflectantes en el área del rostro cubierta por la máscara, manteniendo iluminación y sombras realistas",
    "size": "1024x1024",
    "quality": "high",
    "n": 1
  }'
```

### C. Form-Data oficial (carga directa de archivos binarios locales)

Admite carga directa de un único `-F "image=@file.png"` o varios `-F "image=@file1.png" -F "image=@file2.png"`:

```bash
curl -X POST https://{{domain}}/v1/images/edits \
  -H "Authorization: Bearer sk-your_token_here" \
  -F "model=gpt-image-2.5-flare" \
  -F "image=@/path/to/my_avatar.png" \
  -F "mask=@/path/to/mask_face.png" \
  -F "prompt=Añade unas geniales gafas de sol en el área cubierta por la máscara, manteniendo iluminación y sombras realistas" \
  -F "size=1024x1024" \
  -F "quality=high" \
  -F "n=1"
```

---

## 7. Ejemplos de respuesta (200 OK)

### Formato de retorno URL predeterminado:
```json
{
  "created": 1719441600,
  "data": [
    {
      "url": "https://example.com/output/img_astronaut_gptimage25.png"
    }
  ]
}
```

### Formato de retorno Base64 (cuando se solicita `"response_format": "b64_json"`):
```json
{
  "created": 1719441600,
  "data": [
    {
      "b64_json": "iVBORw0KGgoAAAANSUhEUgAABAAAAAQACAIAAAD..."
    }
  ]
}
```

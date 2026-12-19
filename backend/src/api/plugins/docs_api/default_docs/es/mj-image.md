# Generación de imágenes Midjourney

Compatible con OpenAI: `POST /v1/images/generations`. [Parámetros oficiales de Midjourney](https://docs.midjourney.com/hc/en-us/articles/32859204029709-Parameter-List)

> [!IMPORTANT]
> **Lectura obligatoria antes de integrar**:
> * **Reemplazo del nombre del modelo**: `MJ-v7`, `MJ-v8.1` y `MJ-v8.2` en este documento son **solo nombres de ejemplo**; al realizar llamadas, reemplázalos con los IDs de modelo reales de la sección "Mercado de modelos / Lista de modelos disponibles" de la plataforma.
> * **Generación fija de 4 imágenes**: Cada solicitud genera y devuelve siempre **4** URLs de imágenes candidatas en cuadrícula 2×2 (arreglo `data`); no se admite personalizar la cantidad de imágenes por solicitud.
> * **Parámetros definidos en el prompt**: No se admite especificar resoluciones arbitrarias en píxeles; la relación de aspecto (`--ar`), calidad (`--q`), referencias de estilo/objeto o personaje (`--sref` / `--oref`) y demás parámetros se controlan mediante directivas de sufijo al final del texto `prompt`.

---

## 1. Ejemplos de llamada de generación (POST)

* **Ruta de solicitud**: `https://{{domain}}/v1/images/generations`
* **Cabeceras**: `Authorization: Bearer sk-your_token`, `Content-Type: application/json`

### ① Texto a imagen
```bash
curl -X POST https://{{domain}}/v1/images/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "MJ-v7",
    "prompt": "Futuristic cyberpunk city at night, neon lights, flying drones, rainy street --ar 16:9 --q 2"
  }'
```

### ② Imagen a imagen (referencia de imagen única)
Admite 1 imagen de referencia base por solicitud (JPEG/PNG/WEBP, ≤10 MB), enviada mediante el campo `image`, con `--iw 0-3` (por defecto `1`) para ajustar el peso de la imagen de referencia:
```json
{
  "model": "MJ-v7",
  "image": "https://example.com/reference.png",
  "prompt": "Prompt de ejemplo --ar 16:9 --iw 1.5"
}
```

### ③ Referencia de múltiples imágenes (sujeto / composición / color)
Coloca múltiples URLs de imagen directamente al inicio de `prompt` (separadas por espacios) y combínalas con `--iw` para controlar la intensidad con que las imágenes de referencia influyen en el resultado:
```json
{
  "model": "MJ-v7",
  "prompt": "https://example.com/1.png https://example.com/2.png Dos personas bailando --ar 16:9 --q 2 --iw 1.5"
}
```

### ④ Múltiples imágenes de referencia de estilo (`--sref`)
Sirve para heredar el estilo general (paleta cromática, pincelada, sensación de lente, texturas, etc.) de múltiples imágenes. Separa las URLs con espacios y usa `--sw` (`0`–`1000`, por defecto `100`) para controlar la intensidad del estilo:
```json
{
  "model": "MJ-v8.1",
  "prompt": "A luxury electric SUV driving through a futuristic smart city, cinematic advertising photography --ar 16:9 --q 2 --sref https://example.com/style_car_ad_01.jpg https://example.com/style_neon_city_02.jpg https://example.com/style_lighting_03.jpg --sw 300"
}
```

### ⑤ Omni-referencia: coherencia de personaje / objeto (`--oref`, solo `MJ-v7`)
Sirve para mantener la coherencia de personas, personajes de IP, objetos, vehículos, etc. `--oref` admite únicamente **una** URL de imagen de referencia, junto con `--ow` (`1`–`1000`, predeterminado `100`) para controlar la intensidad. Solo disponible en `MJ-v7`; `MJ-v8.1` y `MJ-v8.2` no admiten `--cref` ni `--oref` (y en `MJ-v7`, `--oref` es incompatible con `--q 4`):
```json
{
  "model": "MJ-v7",
  "prompt": "A young female sci-fi explorer standing in a desert alien planet, wearing a white futuristic spacesuit, cinematic lighting, ultra detailed --ar 9:16 --q 2 --oref https://example.com/character_front.jpg --ow 100"
}
```

### ⑥ Combinación de referencia de contenido + referencia de estilo
Las URLs de imagen al principio de `prompt` actúan como **referencia de contenido/sujeto** (peso controlado por `--iw`), mientras que las URLs después de `--sref` actúan como **referencia de estilo** (peso controlado por `--sw`):
```json
{
  "model": "MJ-v7",
  "prompt": "https://example.com/product_reference_01.jpg https://example.com/product_reference_02.jpg A premium wireless headphone floating above a reflective black surface, commercial product photography, dramatic studio lighting --ar 1:1 --q 2 --iw 1.3 --sref https://example.com/style_luxury_ad_01.jpg https://example.com/style_black_gold_02.jpg --sw 250"
}
```

### ⑦ Combinación de omni-referencia + referencia de estilo (`--oref` + `--sref`, solo `MJ-v7`)
Ideal para la generación coherente de personajes de dramas cortos, avatares virtuales, personajes de anime y portavoces de marca; permite combinar `--oref` (una imagen de referencia de sujeto/personaje + `--ow`) con `--sref` (múltiples imágenes de estilo + `--sw`) (solo `MJ-v7`):
```json
{
  "model": "MJ-v7",
  "prompt": "A handsome young male fantasy warrior walking through a burning battlefield, heroic pose, detailed armor, cinematic composition --ar 16:9 --q 2 --oref https://example.com/hero_face_01.jpg --ow 100 --sref https://example.com/style_epic_fantasy_01.jpg https://example.com/style_movie_color_02.jpg --sw 200"
}
```

---

## 2. Parámetros y capacidades

### 2.1 Campos del cuerpo de la solicitud
| Parámetro | Tipo | Obligatorio | Descripción |
| :--- | :--- | :---: | :--- |
| `model` | `string` | **Sí** | ID de modelo en la plataforma (p. ej., `MJ-v7`, `MJ-v8.1`, `MJ-v8.2`; consulta la lista real de modelos de la plataforma) |
| `prompt` | `string` | **Sí** | Texto del prompt y sufijos de parámetros oficiales (p. ej., `--ar 16:9 --q 2`) |
| `image` | `string / array` | No | URL o Base64 de imagen de referencia única (para referencia múltiple, `--sref` y `--oref` (solo `MJ-v7`), escribe las URLs directamente en `prompt`) |

### 2.2 Relaciones de aspecto estándar (`--ar`) y reglas de resolución
Controla las proporciones de la imagen mediante `--ar W:H` (proporción entera simplificada; no se admiten proporciones decimales no estándar, las cuales se aproximarán automáticamente; máximo nativo de ~1,04 millones de píxeles):
* `1:1` (cuadrado predeterminado, avatares/iconos): `1024×1024` (`2048×2048` tras escalado)
* `16:9` (fondos horizontales/video): `1456×816` / `1024×576` (`2048×1152` tras escalado)
* `9:16` (pantalla vertical móvil/feeds verticales): `816×1456` / `576×1024` (`1152×2048` tras escalado)
* `3:2` (fotografía horizontal): `1344×896` / `1024×682` (`2048×1364` tras escalado)
* `2:3` (pósteres verticales): `682×1024` (`1364×2048` tras escalado)
* `4:3`: `1232×928`; `4:5` (vertical estándar): `819×1024` (`1638×2048` tras escalado); `21:9` (ultra panorámico): `1024×432` (`2048×864` tras escalado)

### 2.3 Matriz de compatibilidad de parámetros de prompt por versión
| Parámetro | Descripción | `MJ-v7` | `MJ-v8.1` | `MJ-v8.2` |
| :--- | :--- | :---: | :---: | :---: |
| `--ar` | Relación de aspecto (p. ej., `--ar 16:9`) | ✅ | ✅ | ✅ |
| `--q` / `--quality` | Nivel de calidad de renderizado | ✅ (`1,2,4`) | ✅ (`1,4`) | ✅ (`1,2,3,4`) |
| `--raw` / `--style raw` | Modo raw, atenúa el embellecimiento predeterminado de MJ | ✅ | ✅ | ✅ |
| `--hd` | Renderizado nativo en alta definición 2K | ❌ | ✅ | ✅ |
| `--chaos` / `--c` | Aleatoriedad y diversidad de resultados (`0`–`100`) | ✅ | ✅ | ✅ |
| `--seed` | Semilla aleatoria para reproducir imágenes | ✅ | ✅ | ✅ |
| `--stylize` / `--s` | Intensidad de estilización (`0`–`1000`, por defecto `250`) | ✅ | ✅ | ✅ |
| `--iw` | Peso de la imagen de referencia (por defecto `1`) | ✅ (`0`–`3`) | ✅ (`0`–`3`) | ✅ (`0`–`3`) |
| `--no` | Excluir elementos | ✅ | ✅ | ✅ |
| `--sref` | Imágenes de referencia de estilo (junto con `--sw 0-1000`, por defecto `100`) | ✅ | ✅ | ✅ |
| `--oref` | Omni-referencia (coherencia de objetos / personajes; con `--ow 1-1000`, predeterminado `100`, imagen única, solo `MJ-v7`) | ✅ | ❌ | ❌ |
| `--cref` | Referencia de personaje (obsoleto, solo V6/Niji 6; en V7 usa `--oref` y en V8.1/V8.2 lo sustituye Edit Model) | ❌ | ❌ | ❌ |
| `--stop` | Detener el renderizado a mitad del proceso | ✅ | ❌ | ❌ |
| `--tile` | Patrones de mosaico sin costuras | ✅ | ✅ | ✅ |
| `--exp` | Mejora dinámica de tonos | ✅ | ✅ | ✅ |
| `--weird` | Nivel de excentricidad surrealista (`0`–`3000`) | ✅ | ✅ | ✅ |
| `--draft` | Modo borrador | ✅ | ✅ (reglas distintas) | ✅ |
| `::` | Ponderación por segmentos de múltiples prompts | ✅ | ❌ | ❌ |

---

## 3. Ejemplo de respuesta (200 OK)

```json
{
  "created": 1719441600,
  "data": [
    { "url": "https://example.com/output/mj_1.png", "size": "1456x816" },
    { "url": "https://example.com/output/mj_2.png", "size": "1456x816" },
    { "url": "https://example.com/output/mj_3.png", "size": "1456x816" },
    { "url": "https://example.com/output/mj_4.png", "size": "1456x816" }
  ]
}
```

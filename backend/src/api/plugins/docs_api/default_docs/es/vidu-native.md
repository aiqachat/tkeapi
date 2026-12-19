# Guía del protocolo nativo oficial de Vidu

Si tu cliente ya utiliza el SDK oficial o cargas útiles nativas de Vidu, puedes apuntar la Base URL directamente a esta plataforma e invocar sin cambios las rutas y campos nativos de Vidu. [Documentación para desarrolladores de Vidu](https://platform.vidu.cn/docs)

### 1. Endpoints de modelos de video (nativo oficial)
* **Texto a video (Text-to-Video)**: `POST /ent/v2/text2video` (requiere modelos compatibles con texto a video, como `viduq2`)
* **Imagen a video (Image-to-Video)**: `POST /ent/v2/img2video` (compatible con `viduq4-preview`, `viduq2`, etc.)
* **Fotograma inicial y final a video (Start-End-to-Video)**: `POST /ent/v2/start-end2video` (requiere modelos compatibles con fotograma inicial y final, como `viduq2`)
* **Referencia a video (Reference-to-Video)**: `POST /ent/v2/reference2video` (compatible con modelos de referencia múltiple de sujetos/audio como `viduq4-preview`)
* **Consulta de estado de tarea y resultados**: `GET /ent/v2/tasks/{id}/creations`

### 2. Autenticación y especificaciones generales
* **Autenticación**: Envía el token Bearer en la cabecera HTTP:
  ```http
  Authorization: Bearer sk-your_token_here
  ```
* **Respuesta al crear tarea**: Incluye el ID de tarea `task_id`, el tipo `type`, el estado `state: "created"`, el nombre del modelo `model` y los parámetros enviados;
* **Respuesta de consulta (Polling)**: Incluye la clave primaria de tarea `id`, el tipo `type`, el estado `state` (`"success"` / `"failed"` / `"processing"` / `"queueing"`), el código de error `err_code` y el arreglo `creations` (con `id`, `url` y `cover_url` de cada video generado).

### 3. Ejemplos de llamada nativa (Curl)

#### A. Enviar tarea de imagen a video (ejemplo con viduq4-preview)
```bash
curl -X POST https://{{domain}}/ent/v2/img2video \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "viduq4-preview",
    "prompt": "La chica de la imagen gira la cabeza y sonríe suavemente mientras la brisa agita su cabello, iluminación cinematográfica realista",
    "images": [
      "https://example.com/girl_portrait.png"
    ],
    "duration": 5,
    "resolution": "1080p",
    "aspect_ratio": "16:9",
    "audio": true
  }'
```

#### B. Enviar tarea de texto a video (requiere un modelo compatible con texto a video)
```bash
curl -X POST https://{{domain}}/ent/v2/text2video \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "viduq2",
    "prompt": "Un adorable cachorro Shiba Inu corriendo felizmente por praderas verdes con brisa suave bajo un sol radiante, ultra realista",
    "duration": 5,
    "resolution": "1080p",
    "aspect_ratio": "16:9",
    "audio": true
  }'
```

#### C. Consultar estado de la tarea (Polling)
```bash
curl -X GET https://{{domain}}/ent/v2/tasks/1250000000-vidu999/creations \
  -H "Authorization: Bearer sk-your_token_here"
```

### 4. Notas de compatibilidad
* Si usas aplicaciones estándar o el SDK de OpenAI, puedes seguir utilizando `/v1/video/generations`;
* Si ya integraste el SDK oficial de Vidu o scripts con formato oficial, usa directamente `/ent/v2/*`;
* Ambas entradas de protocolo comparten los mismos permisos de clave, canales con balanceo de carga y sistema de facturación.

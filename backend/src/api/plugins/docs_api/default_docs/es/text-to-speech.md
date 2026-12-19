# API de Texto a Voz (Text-to-Speech)

Endpoint de síntesis de voz compatible con OpenAI: `POST /v1/audio/speech`.

### 1. Síntesis de voz
* **Ruta**: `/v1/audio/speech`
* **Método**: `POST`
* **Autenticación**: `Authorization: Bearer sk-your_token`

#### Parámetros de solicitud
| Parámetro | Tipo | Requerido | Descripción |
| :--- | :--- | :--- | :--- |
| `model` | `string` | Sí | Nombre del modelo TTS, p. ej. `tts-1`, `tts-1-hd`, `gpt-4o-mini-tts` (también compatible con modelos de audio de proveedores integrados) |
| `input` | `string` | Sí | Texto a convertir en voz; la longitud máxima depende de la especificación del modelo |
| `voice` | `string` | Sí | Identificador de voz: voces estándar de OpenAI (`alloy`, `echo`, `fable`, `onyx`, `nova`, `shimmer`, `ash`, `coral`, `sage`) o ID de voz del proveedor |
| `response_format` | `string` | No | Formato de audio de salida: `mp3` (predeterminado), `opus`, `aac`, `flac`, `wav`, `pcm` |
| `speed` | `number` | No | Multiplicador de velocidad (rango estándar OpenAI `0.25`–`4.0`, predeterminado `1.0`) |
| `instructions` | `string` | No | Opcional, instrucciones de estilo/tono en lenguaje natural (modelos compatibles como `gpt-4o-mini-tts`) |

#### Ejemplo de llamada
```bash
curl -X POST https://{{domain}}/v1/audio/speech \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -o output.mp3 \
  -d '{
    "model": "tts-1",
    "input": "Hola, bienvenido al servicio unificado de texto a voz.",
    "voice": "alloy",
    "response_format": "mp3",
    "speed": 1.0
  }'
```

> [!NOTE]
> Este endpoint devuelve un flujo binario de audio sin procesar (`Content-Type` establecido en `audio/mpeg` o el MIME correspondiente) listo para guardarse como archivo de audio.

> [!TIP]
> Ejemplos y parámetros de modelos de audio Doubao (`doubao-seed-audio-1-5-261128`, `doubao-seed-tts-3.0`, `seed-tts-2.0`, `seed-audio-1.0`) en **[Doubao Audio y TTS]({{doc:volc-audio}})**.
> Ejemplos y parámetros de modelos de audio Qwen (`qwen-audio-3.1-tts-flash`, `plus`, `next`) en **[Audio y TTS Qwen]({{doc:qwen-audio}})**.

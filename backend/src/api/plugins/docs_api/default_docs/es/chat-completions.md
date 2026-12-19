# Endpoints de chat y respuestas

Interfaz de chat compatible con OpenAI. Sigue los ejemplos a continuación para integrarla.

### 1. Endpoint de chat (Chat Completions)
* **Ruta**: `/v1/chat/completions`
* **Método de solicitud**: `POST`

#### Descripción de parámetros principales de la solicitud
| Parámetro | Tipo | Obligatorio | Descripción |
| :--- | :--- | :--- | :--- |
| `model` | `string` | Sí | Nombre del modelo de destino, p. ej., `gpt-4o`, `claude-3-5-sonnet-20241022`, `gemini-1.5-pro` |
| `messages` | `array` | Sí | Arreglo de mensajes del historial de conversación, p. ej., `[{"role": "user", "content": "Hola"}]` |
| `stream` | `boolean` | No | `true` streaming carácter por carácter (SSE) / `false` respuesta completa de una vez (predeterminado `false`) |
| `temperature` | `number` | No | Temperatura de muestreo (0~2); valores más altos aumentan la aleatoriedad, recomendado `0.7` ~ `1.0` |
| `max_tokens` | `integer` | No | Límite máximo de tokens generados por el modelo |
| `tools` | `array` | No | Lista de herramientas (Function Calling) que el modelo puede invocar |

#### Ejemplo de llamada en terminal (Curl)
```bash
curl -X POST https://{{domain}}/v1/chat/completions \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-4o",
    "messages": [
      {"role": "system", "content": "You are a helpful assistant."},
      {"role": "user", "content": "Por favor, explica qué es el entrelazamiento cuántico."}
    ],
    "stream": false
  }'
```

### 2. Endpoint Responses
* **Ruta**: `/v1/responses`
* **Método de solicitud**: `POST`

> [!NOTE]
> Si tu cliente ya utiliza el formato de cuerpo de solicitud Responses, puedes llamar a `/v1/responses`. La facturación, las cuotas y los registros de uso siguen aplicándose.

#### Ejemplo de solicitud
```json
{
  "model": "gpt-4o",
  "input": [
    {"role": "user", "content": "Contenido de solicitud pass-through"}
  ],
  "stream": false
} 
```
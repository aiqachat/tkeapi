# Guía de la API nativa de Google Gemini

Si utilizas el SDK de Google o el formato de solicitud de Gemini, llama a las rutas siguientes con la clave API de esta plataforma. [Documentación oficial de Gemini API](https://ai.google.dev/gemini-api/docs/generate-content/image-generation?hl=zh-cn)

### 1. Generación de texto (Non-stream)
* **Ruta nativa oficial**: `/v1/models/{model}:generateContent` (compatible con `/v1beta/models/{model}:generateContent`)
* **Método de solicitud**: `POST`

### 2. Generación en streaming (Streaming)
* **Ruta nativa oficial**: `/v1/models/{model}:streamGenerateContent` (compatible con `/v1beta/models/{model}:streamGenerateContent`)
* **Método de solicitud**: `POST`

#### Ejemplo de carga útil de solicitud principal (Payload)
```json
{
  "contents": [
    {
      "role": "user",
      "parts": [
        {
          "text": "Actúa como mi asistente personal de viajes y planifica un itinerario de 3 días para ver los cerezos en flor en Kioto."
        }
      ]
    }
  ],
  "systemInstruction": {
    "parts": [
      {
        "text": "Eres un planificador de viajes profesional con un tono amable y con sentido del humor."
      }
    ]
  },
  "generationConfig": {
    "temperature": 0.4,
    "maxOutputTokens": 2000,
    "responseMimeType": "text/plain"
  }
}
```

### 3. Interfaz de interacción unificada Interactions (v1 / v1beta)
* **Ruta nativa oficial**: `/v1/interactions` (compatible con `/v1beta/interactions`)
* **Método de solicitud**: `POST`

La interfaz de interacción unificada de Google Gemini permite especificar directamente `model` (o `agent`) e `input` (texto, multimodal o interacción multiturno), y admite parámetros nativos como `system_instruction`, `tools` y `response_format`.

#### Ejemplo de carga útil de solicitud principal (Payload)
```json
{
  "model": "gemini-2.5-flash",
  "input": "Ayúdame a planificar un viaje de 3 días para ver los cerezos en flor en Kioto.",
  "system_instruction": "Eres un planificador de viajes profesional con un tono amable y con sentido del humor.",
  "stream": false
}
```

#### Métodos de autenticación (elige uno de los tres)
* Encabezado estándar: `Authorization: Bearer sk-your_token`
* Encabezado de Google: `X-Goog-Api-Key: sk-your_token`
* Parámetro al final de la URL: `?key=sk-your_token`
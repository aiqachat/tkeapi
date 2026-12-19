# Guía de la API nativa de Anthropic Claude

Ruta compatible con Anthropic Messages. Puedes enviar directamente cuerpos de solicitud de Claude (como `claude-3-5-sonnet-20241022`). [Documentación oficial de Messages API](https://docs.anthropic.com/en/api/messages)

### 1. Diálogo de generación de mensajes (Messages API)
* **Ruta de solicitud**: `/v1/messages`
* **Método de solicitud**: `POST`

#### Descripción de parámetros principales de la solicitud
* **model** (string, obligatorio)
  Especifica el nombre del modelo Claude, como `claude-3-5-sonnet-20241022`.
* **messages** (array, obligatorio)
  Arreglo del historial de conversación, estructurado como `[{"role": "user", "content": "Hola"}]`.
* **max_tokens** (integer, obligatorio)
  Límite máximo de tokens generados. Nota: El protocolo oficial de Anthropic exige rellenar este parámetro.
* **system** (string, opcional)
  Prompt del sistema (System Prompt), utilizado para definir el rol y el comportamiento del modelo.
* **stream** (boolean, opcional)
  `true` respuesta en streaming token a token (SSE) / `false` respuesta completa de una vez (por defecto `false`).
* **temperature** (number, opcional)
  Temperatura de muestreo, comprendida entre `0.0` y `1.0`.

#### Ejemplo de llamada (Curl)
```bash
curl -X POST https://{{domain}}/v1/messages \
  -H "x-api-key: sk-your_token" \
  -H "anthropic-version: 2023-06-01" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "claude-3-5-sonnet-20241022",
    "max_tokens": 1024,
    "messages": [
      {"role": "user", "content": "Hola, describe tus características principales en una oración."}
    ]
  }'
```

### 2. Métodos de autenticación de la API
Al llamar a la interfaz nativa de Claude, el gateway admite los siguientes dos encabezados de autenticación:
1. **Autenticación unificada con Bearer Token (Recomendado)**:
   ```http
   Authorization: Bearer sk-your_token
   ```
2. **Clave API oficial de Anthropic**:
   ```http
   x-api-key: sk-your_token
   ```
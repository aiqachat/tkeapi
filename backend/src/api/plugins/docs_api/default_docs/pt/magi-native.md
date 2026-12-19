# Protocolo Nativo MAGI-2 e Compatível com Ark

Aponte a Base URL do seu cliente Sand.ai ou SDK Ark para esta plataforma e substitua a chave de API. [Documentação Sand.ai](https://platform.sand.ai/docs/get-started)

### 1. Endpoints oficiais
* **Envio nativo Sand.ai**: `POST /v2/generations`
* **Consulta nativa Sand.ai**: `GET /v2/generations/{id}`
* **Envio compatível Ark**: `POST /compatible/ark/api/v3/contents/generations/tasks`
* **Consulta compatível Ark**: `GET /compatible/ark/api/v3/contents/generations/tasks/{id}`
* **Cabeçalho de autenticação**: `Authorization: Bearer sk-your_token_here`

### 2. Status e restrições
* **Nativo (`/v2/generations/{id}`)**: `queued`, `processing`, `succeeded` (`output.videoUrl`), `failed`, `canceled`.
* **Ark (`/compatible/ark/.../{id}`)**: `queued`, `running`, `succeeded` (`content.video_url`), `failed`, `cancelled`, `expired`.
* **Restrições**: `1080p` fixo (por área de pixels equivalente ≈ `1920×1080`), `4`–`30` s ou `-1` adaptável, aceita proporção `adaptive`, áudio ativo por padrão, `safetyIdentifier` / `safety_identifier` ecoado literalmente na consulta, apenas URLs `https://` públicas, omitir `watermark`.

### 3. Exemplos

#### A. Referência multimodal nativa Sand.ai (`POST /v2/generations`)
```bash
curl -X POST https://{{domain}}/v2/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "magi-2",
    "parts": [
      { "type": "text", "text": "Uma dançarina em seda carmesim dança em um beco de pedra iluminado por lanternas ao som de guqin" },
      { "type": "reference_image", "image": { "url": "https://example.com/dancer.png" } },
      { "type": "reference_audio", "audio": { "url": "https://example.com/guqin.mp3" } }
    ],
    "duration": 6,
    "aspectRatio": "16:9",
    "resolution": "1080p",
    "generateAudio": true
  }'
```

#### B. Quadro inicial e final compatível Ark (`POST /compatible/ark/api/v3/contents/generations/tasks`)
```bash
curl -X POST https://{{domain}}/compatible/ark/api/v3/contents/generations/tasks \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "magi-2",
    "content": [
      { "type": "text", "text": "A névoa matinal se dissipa enquanto a câmera desliza suavemente para um lago alpino ensolarado" },
      { "type": "image_url", "image_url": { "url": "https://example.com/start.png" }, "role": "first_frame" },
      { "type": "image_url", "image_url": { "url": "https://example.com/end.png" }, "role": "last_frame" }
    ],
    "duration": 5,
    "ratio": "16:9",
    "generate_audio": true
  }'
```

> [!TIP]
> No SDK oficial Ark, defina `base_url` como `https://{{domain}}/compatible/ark/api/v3`; consulte via `GET /v2/generations/{id}` ou `/compatible/ark/api/v3/contents/generations/tasks/{id}`. Veja **[Vídeo MAGI-2]({{doc:magi-video}})** para a lista completa de parâmetros.

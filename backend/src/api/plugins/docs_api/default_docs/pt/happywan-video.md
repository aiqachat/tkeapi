# Vídeo HappyWan

Os modelos tudo-em-um do Alibaba Bailian `happywan` (padrão) e `happywan-prime` (rápido) suportam `480P`–`1080P`, até `45s` com áudio, texto para vídeo, quadros-chave, referência multimodal, edição e extensão. Ref. oficial: [HappyWan API](https://docs.bailian.console.aliyun.com/zh/model-studio/happywan-video-generation-api-reference).

- **Compatível com OpenAI (recomendado)**: Enviar `POST /v1/video/generations`; consultar `GET /v1/video/generations/{task_id}` (ou `/v1/tasks/{task_id}`)
- **Passthrough nativo Bailian**: Enviar `POST /api/v1/services/aigc/video-generation/video-synthesis` (cabeçalho `X-DashScope-Async: enable`); consultar `GET /api/v1/tasks/{task_id}`

> [!NOTE]
> - **Padrões e limites**: `1080P`, `duration: -1` (adaptativo ou `2`–`45`), `ratio: "adaptive"`, `audio: true` (mesmo preço com/sem áudio), `output_format: "mp4"`; limites: imagens ≤ 50, vídeos ≤ 10, áudios ≤ 10.
> - **Exclusão e imagem única**: Quadros inicial/final (`first_frame` / `last_frame`) e referências (`reference_*`) não se misturam. Com vídeos/áudios ou `reference_task_type` (`reference` / `edit` / `extend`), uma única imagem mapeia para `reference_image`.

---

## 1. Integração compatível com OpenAI (POST)

### A. Texto para vídeo
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "happywan-prime",
    "prompt": "Um gatinho correndo por um telhado ao luar com luzes neon piscando ao longe, plano cinematográfico",
    "resolution": "1080P", "ratio": "16:9", "duration": 5, "audio": true
  }'
```

### B. Quadros inicial/final (com retorno do último quadro)
> 1 URL = `first_frame`, 2+ URLs = `reference_image`; informe `role` para quadros inicial/final.

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "happywan-prime",
    "prompt": "A câmera avança de um campo de flores para um pôr do sol dourado acima das nuvens",
    "images": [
      { "url": "https://example.com/first.png", "role": "first_frame" },
      { "url": "https://example.com/last.png", "role": "last_frame" }
    ],
    "resolution": "1080P", "ratio": "adaptive", "duration": 5, "return_last_frame": true
  }'
```

### C. Referência multimodal (Imagem + Vídeo + Áudio)
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "happywan-prime",
    "prompt": "Use movimento do vídeo 1 com personagem da imagem 1 e cena da imagem 2, sincronizado ao áudio 1",
    "reference_task_type": "reference",
    "images": [{ "url": "https://example.com/char.png", "role": "reference_image" }, { "url": "https://example.com/scene.png", "role": "reference_image" }],
    "videos": ["https://example.com/motion.mp4"],
    "audios": ["https://example.com/voice.mp3"],
    "resolution": "1080P", "ratio": "adaptive", "duration": -1
  }'
```

### D. Edição e extensão de vídeo
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "happywan-prime",
    "prompt": "Transforme o vídeo 1 em stop-motion de massinha preservando movimento e áudio original",
    "reference_task_type": "edit",
    "videos": ["https://example.com/source.mp4"],
    "resolution": "1080P", "ratio": "adaptive", "duration": -1
  }'
```
> **Extensão**: altere `reference_task_type` para `"extend"`, mantenha `ratio: "adaptive"` e envie apenas `videos`.

---

## 2. Consultar resultado (GET)
```bash
curl -X GET https://{{domain}}/v1/video/generations/video_task_001 -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. Referência de parâmetros

| Parâmetro | Tipo | Obrigatório | Padrão | Descrição |
| :--- | :--- | :---: | :--- | :--- |
| `model` | `string` | **Sim** | - | `happywan` (padrão) ou `happywan-prime` (rápido) |
| `prompt` | `string` | Não | - | Prompt de texto (obrigatório sem `media`) |
| `images` / `image_urls` | `array` | Não | - | URL ou `{url, role}` (≤ 50; 1 URL = `first_frame`, 2+ = `reference_image`) |
| `videos` / `audios` | `array` | Não | - | URLs de vídeo / áudio de referência (≤ 10 cada; `reference_video` / `reference_audio`) |
| `reference_task_type` | `string` | Não | `"auto"` | `auto`, `reference`, `edit` (`duration=-1`, `ratio="adaptive"`), `extend` (`ratio="adaptive"`, só `videos`) |
| `resolution` / `size` | `string` | Não | `"1080P"` | `480P`, `720P`, `1080P` |
| `ratio` | `string` | Não | `"adaptive"` | `adaptive`, `16:9`, `9:16`, `4:3`, `3:4`, `1:1`, `21:9` |
| `duration` | `integer` | Não | `-1` | `-1` (adaptativo) ou inteiro `2`–`45` s |
| `audio` / `generate_audio` | `boolean` | Não | `true` | `true` gerar áudio / `false` mudo (mesmo preço) |
| `output_format` | `string` | Não | `"mp4"` | `mp4` ou `mov` |
| `return_last_frame` | `boolean` | Não | `false` | `true` retornar link JPEG do último quadro / `false` não retornar |
| `watermark` / `seed` | `bool/int` | Não | `false/-` | `watermark`: `true` com marca d'água / `false` sem; `seed`: semente aleatória inteira |

---

## 4. Passthrough nativo Bailian (Migração SDK)

Clientes DashScope SDK: **aponte apenas a Base URL para `https://{{domain}}`** com seu token (consulta em `GET /api/v1/tasks/{task_id}`):

```bash
curl -X POST https://{{domain}}/api/v1/services/aigc/video-generation/video-synthesis \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "X-DashScope-Async: enable" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "happywan-prime",
    "input": {
      "prompt": "Cena de dança urbana com personagem da imagem 1 e movimento do vídeo 1",
      "media": [{ "type": "reference_image", "url": "https://example.com/role.png" }, { "type": "reference_video", "url": "https://example.com/dance.mp4" }]
    },
    "parameters": { "reference_task_type": "reference", "resolution": "1080P", "ratio": "adaptive", "duration": -1, "audio": true, "output_format": "mp4", "return_last_frame": true }
  }'
```

---

## 5. Exemplos de resposta

**Envio**: `{"id":"video_task_001","task_id":"video_task_001","status":"pending"}`

**Concluído**:
```json
{
  "id": "video_task_001",
  "status": "completed",
  "data": [{ "url": "https://example.com/output/happywan.mp4", "last_frame_url": "https://example.com/output/happywan_last.jpg" }]
}
```

O polling assíncrono pode retornar `"status": "failed"` mesmo com HTTP 200; consulte [Códigos de Erro e Solução de Problemas do Gateway]({{error_codes_href}}).

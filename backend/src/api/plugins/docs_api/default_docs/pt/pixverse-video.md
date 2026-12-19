# Vídeo PixVerse V7

O modelo de geração de vídeo PixVerse V7 (`pixverse-v7-jm`) oferece suporte a texto para vídeo, imagem para vídeo pelo primeiro quadro e referência multimodal (imagem / vídeo / áudio) via protocolo assíncrono compatível com OpenAI.

- **Compatível com OpenAI**: Envie em `POST /v1/video/generations` e consulte em `GET /v1/video/generations/{task_id}` (ou `GET /v1/tasks/{task_id}`)

> [!NOTE]
> - **Padrões e intervalos**: Padrão `resolution: "720p"` (`480p`, `720p`, `1080p`, `2k`; **`4k` não é suportado**), `ratio: "16:9"` (`16:9`, `4:3`, `3:2`, `21:9`, `1:1`, `9:16`, `3:4`, `2:3`; **`adaptive` não é suportado**) e `duration: 5` (`4`–`60` segundos inteiros).
> - **Restrições de modo e mídia**: **Quadro final (`last_frame`) não é suportado**. O modo primeiro quadro aceita apenas 1 imagem e não pode ser misturado com mídia de referência. Em `images`, 1 URL simples assume `first_frame`, enquanto 2+ URLs simples ou envio com `videos`/`audios` assumem `reference_image` (para enviar 1 única imagem de referência sem vídeo/áudio, informe `{ "url": "...", "role": "reference_image" }` explicitamente). Total de mídias de referência ≤ 40 (imagens ≤ 30; vídeos ≤ 5 de 3–30 s cada e total ≤ 30 s; áudios ≤ 5 de 3–30 s cada e total < 30 s; áudio não pode ser enviado sozinho). URLs públicas devem permitir download direto sem autenticação.
> - **Cobrança e retenção**: Cobrado por `(duração de saída + duração total dos vídeos de referência) × taxa de resolução` (primeiro quadro, imagens e áudio de referência são gratuitos). Com `videos`, o `usage` final inclui `input_video_duration`, `output_video_duration` e `duration` total. As URLs de resultado permanecem válidas por até 72 horas; faça o download rapidamente.

---

## 1. Enviar tarefa de geração de vídeo (POST)

### A. Texto para vídeo
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "pixverse-v7-jm",
    "prompt": "Pôr do sol à beira-mar, ondas batendo nas rochas, panorâmica lateral lenta, iluminação cinematográfica",
    "resolution": "720p",
    "ratio": "16:9",
    "duration": 5
  }'
```

### B. Imagem para vídeo (primeiro quadro)
> Suporta apenas 1 imagem de primeiro quadro e não pode ser misturada com imagens de referência, vídeos ou áudio (`last_frame` não é suportado).

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "pixverse-v7-jm",
    "prompt": "O personagem se vira e caminha em direção à câmera sob luz natural do dia",
    "images": ["https://example.com/first.png"],
    "resolution": "1080p",
    "ratio": "16:9",
    "duration": 5
  }'
```

### C. Referência multimodal (Imagem + Vídeo + Áudio)
> Áudio não pode ser enviado sozinho e deve ser combinado com `images` ou `videos`.

```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "pixverse-v7-jm",
    "prompt": "Use o personagem da imagem de referência, siga o movimento de câmera do vídeo de referência e o ritmo do áudio em uma rua noturna chuvosa",
    "images": [{ "url": "https://example.com/role.png", "role": "reference_image" }],
    "videos": ["https://example.com/camera.mp4"],
    "audios": ["https://example.com/bgm.mp3"],
    "resolution": "720p",
    "ratio": "9:16",
    "duration": 8
  }'
```

---

## 2. Consultar resultado da tarefa (GET)
```bash
curl -X GET https://{{domain}}/v1/video/generations/vt_019c8d85-75fd-7a31-b33f-8cf90e83a62b \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. Dicionário de parâmetros

| Parâmetro | Tipo | Obrigatório | Padrão | Descrição |
| :--- | :--- | :---: | :--- | :--- |
| `model` | `string` | **Sim** | - | ID do modelo, ex.: `pixverse-v7-jm` |
| `prompt` | `string` | **Sim** | - | Texto de comando, até 20.000 caracteres |
| `images` / `image_urls` | `array` | Não | - | Primeiro quadro (1) ou imagens de referência (≤ 30, URL pública ou Base64); 1 URL assume `first_frame`, 2+ ou com `videos`/`audios` assumem `reference_image`; informe `role: "reference_image"` para imagem de referência única; `last_frame` não suportado |
| `videos` | `array` | Não | - | URLs HTTP/HTTPS públicas dos vídeos de referência (≤ 5 clipes, 3–30 s cada, total ≤ 30 s) |
| `audios` | `array` | Não | - | URLs HTTP/HTTPS públicas de áudio de referência (≤ 5 faixas, 3–30 s cada, total < 30 s; requer `images` ou `videos`, sem cobrança) |
| `resolution` | `string` | Não | `"720p"` | Resolução: `480p`, `720p`, `1080p`, `2k` (`4k` não suportado) |
| `ratio` | `string` | Não | `"16:9"` | Proporção: `16:9`, `4:3`, `3:2`, `21:9`, `1:1`, `9:16`, `3:4`, `2:3` (`adaptive` não suportado) |
| `duration` | `integer` | Não | `5` | Duração de saída em segundos inteiros (`4`–`60`) |
| `callback_url` | `string` | Não | - | URL de webhook de conclusão assíncrona (HTTPS acessível publicamente) |

---

## 4. Exemplos de retorno

**Envio**: `{"id":"vt_019c8d85-75fd-7a31-b33f-8cf90e83a62b","object":"video.generation","status":"pending","created":1783819200}`

**Concluído** (ex.: saída 8 s + vídeo de referência 6 s):
```json
{
  "id": "vt_019c8d85-75fd-7a31-b33f-8cf90e83a62b",
  "object": "video.generation",
  "status": "completed",
  "created": 1783819200,
  "data": [{ "url": "https://example.com/output/pixverse_v7.mp4" }],
  "usage": {
    "SR": 720,
    "ratio": "9:16",
    "input_video_duration": 6,
    "output_video_duration": 8,
    "duration": 14
  }
}
```

O polling assíncrono pode retornar `"status": "failed"` mesmo com HTTP 200; consulte [Códigos de Erro e Solução de Problemas do Gateway]({{error_codes_href}}).
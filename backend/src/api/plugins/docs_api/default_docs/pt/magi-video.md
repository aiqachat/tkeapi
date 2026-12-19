# Vídeo MAGI-2

O modelo audiovisual `magi-2` da Sand.ai entrega **saída 1080p, durações inteiras de 4 a 30 s e áudio sincronizado por padrão**, cobrindo texto para vídeo, quadro inicial/final e referência multimodal (imagens, vídeos, áudio).

* **Compatível com OpenAI**: Criar `POST /v1/video/generations`, consultar `GET /v1/video/generations/{task_id}` (ou `/v1/tasks/{task_id}`)
* **Nativo Sand.ai**: Criar `POST /v2/generations`, consultar `GET /v2/generations/{id}`
* **Compatível com Ark**: Criar `POST /compatible/ark/api/v3/contents/generations/tasks`, consultar `GET /compatible/ark/api/v3/contents/generations/tasks/{id}` (veja **[MAGI-2 Nativo]({{doc:magi-native}})**)

> [!NOTE]
> * **Padrões**: Resolução fixa `1080p` (escalada por área de pixels equivalente ≈ `1920×1080`); `duration` inteira `4`–`30` s ou `-1` adaptável (padrão `5`); `generate_audio` / `generateAudio` `true` por padrão.
> * **URLs de mídia**: Apenas URLs `https://` públicas (≤ 10 imagens, ≤ 5 vídeos ≤ 30 s total, ≤ 5 áudios ≤ 30 s total).
> * **Quadros vs. Multi-imagem**: Passe 1 imagem ou `role: "first_frame"` / `"last_frame"` em `images` para controle de quadros; ≥ 2 URLs simples (ou `role: "reference_image"`) usa referência multi-imagem.
> * **Sem `watermark`**: O protocolo oficial rejeita `watermark`; tarefas concluídas retornam URLs diretas sem autenticação.

---

## 1. Enviar tarefa (POST)

* **POST**: `https://{{domain}}/v1/video/generations`
* **Cabeçalho de autenticação**: `Authorization: Bearer sk-your_token_here`

### A. Texto para vídeo
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "magi-2",
    "prompt": "Rua cyberpunk em Tóquio sob chuva noturna, letreiros neon refletidos no asfalto molhado, câmera avançando devagar com som de chuva e trânsito distante",
    "duration": 5,
    "ratio": "16:9",
    "resolution": "1080p",
    "generate_audio": true
  }'
```

### B. Quadro inicial / final
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "magi-2",
    "prompt": "Transição cinematográfica suave de um pico nevado ao amanhecer para um mar de nuvens douradas ao pôr do sol, câmera subindo lentamente com brisa leve",
    "images": [
      { "url": "https://example.com/first_frame.png", "role": "first_frame" },
      { "url": "https://example.com/last_frame.png", "role": "last_frame" }
    ],
    "duration": 8,
    "ratio": "16:9",
    "generate_audio": true
  }'
```

### C. Referência multimodal
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "magi-2",
    "prompt": "Manter a aparência do personagem das imagens e o movimento de câmera do vídeo de referência caminhando por um píer de madeira à beira-mar com a melodia ambiente",
    "images": ["https://example.com/character_1.png", "https://example.com/scene_ref.png"],
    "videos": ["https://example.com/motion_ref.mp4"],
    "audios": ["https://example.com/bgm_ref.mp3"],
    "duration": 10,
    "ratio": "16:9",
    "generate_audio": true
  }'
```

---

## 2. Consultar resultado (GET)

```bash
curl -X GET https://{{domain}}/v1/video/generations/task_01jxyz... \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. Dicionário de parâmetros

| Compatível OpenAI | Nativo Sand.ai (`/v2/generations`) | Compatível Ark (`/compatible/ark/...`) | Tipo | Obrigatório | Padrão | Descrição e limites |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| `model` | `model` | `model` | `string` | **Sim** | - | ID do modelo, ex.: `magi-2`. |
| `prompt` | `parts[type="text"].text` | `content[type="text"].text` | `string` | Cond. | - | Descrição da cena e movimento (máx. 15.000 caracteres; obrigatório em texto-para-vídeo, opcional no Ark oficial com mídias/quadros, embora alguns relays ainda exijam). |
| `images` / `image_urls` | `parts[type="reference_image"].image.url` | `content[type="image_url"]` (`role: "first_frame" \| "last_frame" \| "reference_image"`) | `array` | Não | - | URLs ou objetos `{url, role}` de imagem (máx. 10; 1 = quadro inicial, suporta `first_frame` / `last_frame` / `reference_image`, ≥ 2 URLs simples = multi-referência). |
| `videos` | `parts[type="reference_video"].video.url` | `content[type="video_url"].video_url.url` | `array` | Não | - | URLs de vídeos de referência (máx. 5; 2–30 s cada, total ≤ 30 s). |
| `audios` | `parts[type="reference_audio"].audio.url` | `content[type="audio_url"].audio_url.url` | `array` | Não | - | URLs de áudio de referência (máx. 5; total ≤ 30 s). |
| `duration` | `duration` | `duration` | `integer` | Não | `5` | Duração em segundos (inteiro `4`–`30` ou `-1` adaptável). |
| `ratio` | `aspectRatio` | `ratio` | `string` | Não | `"16:9"` | Proporção: `"21:9"`, `"16:9"`, `"4:3"`, `"1:1"`, `"3:4"`, `"9:16"` ou `"adaptive"` (nativo também aceita `w:h`). |
| `resolution` | `resolution` | `resolution` | `string` | Não | `"1080p"` | Resolução de saída (apenas `"1080p"`; calculada por área equivalente, ex.: `21:9` ≈ `2206×946`). |
| `generate_audio` | `generateAudio` | `generate_audio` | `boolean` | Não | `true` | `true` gerar áudio / `false` mudo. |
| `enhance_prompt` | `enhancePrompt` | `enhance_prompt` | `boolean` | Não | `false` | `true` ativar / `false` desativar aprimoramento de prompt. |
| `seed` | `seed` | `seed` | `integer` | Não | `-1` | Semente aleatória (`-1` aleatório ou `0`–`4294967295`). |
| - | - | `omni_reference_task_type` | `string` | Não | - | Modo de referência multimodal (opcional no Ark, ex.: `"auto"`). |
| `safety_identifier` | `safetyIdentifier` | `safety_identifier` | `string` | Não | - | Identificador de segurança do usuário final (1–64 caracteres ASCII imprimíveis sem espaços, ecoado na consulta). |

---

## 4. Exemplo de resposta

```json
{
  "id": "task_01jxyz1234567890",
  "object": "video.generation",
  "status": "completed",
  "created": 1796378400,
  "data": [{ "url": "https://cdn.example.com/videos/magi2_output.mp4" }]
}
```

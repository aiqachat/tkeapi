# API de Geração de Vídeo

Endpoint assíncrono de vídeo compatível com OpenAI: `/v1/video/generations`. A maioria dos modelos de vídeo é assíncrona: primeiro **envie a tarefa**, depois **consulte (polling) o resultado**.

### 1. Enviar Tarefa de Vídeo
* **Caminho**: `/v1/video/generations`
* **Método da Solicitação**: `POST`

#### Descrição dos Parâmetros Principais
| Parâmetro | Tipo | Obrigatório | Descrição |
| :--- | :--- | :--- | :--- |
| `model` | `string` | Sim | Nome do modelo de geração de vídeo, ex.: `doubao-seedance-2-5`, `kling-v3-omni`, `happywan-prime`, `pixverse-v7-jm`, `wan3.0-video` (Alibaba Bailian) |
| `prompt` | `string` | Sim | Texto do prompt descrevendo o movimento e os elementos visuais do vídeo |
| `negative_prompt` | `string` | Não | Prompt negativo para evitar elementos visuais indesejados |
| `images` / `image_urls` | `array` | Não | Array de objetos/URLs de imagens de referência (`image_urls` tem exatamente o mesmo comportamento que `images`). Suporta URL HTTP ou Base64. 1 imagem geralmente atua como primeiro quadro; 2 imagens especificam os quadros inicial e final; 3 ou mais são usadas para referência multi-imagem (Kling/Volcengine etc.) |
| `videos` | `array` | Não | Array de URLs de vídeos de referência para geração vídeo-para-vídeo ou controle de movimento (ex.: referência de vídeo Kling Omni / Bytefor) |
| `audios` | `array` | Não | Array de URLs de áudios de referência para trilha sonora ou referência de áudio (ex.: Volcengine Ark / Bytefor etc.) |
| `files` | `array` | Não | URLs de arquivos de referência (Wan etc.; `role` padrão `file`) |
| `links` | `array` | Não | URLs de páginas web de referência (Wan etc.; `role` padrão `link`) |
| `resolution` | `string` | Não | Nível de resolução: `480p` / `720p` / `1080p` / `2k` / `4k` (adaptação automática ao provedor) |
| `ratio` | `string` | Não | Proporção: `16:9` / `9:16` / `1:1` / `4:3` / `3:4` / `21:9` / `adaptive` (adaptativo; Seedance 2.5 exige `adaptive` em primeiro quadro/edição/extensão) |
| `duration` | `integer` | Não | Duração (segundos inteiros, ex.: `5`, `10`; Seedance 2.5 suporta `4`–`30` ou `-1` duração inteligente, 2.0 suporta `4`–`15` ou `-1`) |
| `generate_audio` | `boolean` | Não | `true` gerar áudio e efeitos / `false` mudo (padrão do modelo se omitido) |
| `watermark` | `boolean` | Não | `true` com marca d'água / `false` sem marca d'água (padrão `false`; efetivo em Volcengine/Bailian/Kling/MiniMax etc.) |
| `web_search` | `boolean` | Não | `true` ativar / `false` desativar busca na web (padrão `false`; efetivo em Volcengine etc.) |
| `seed` | `integer` | Não | Semente aleatória inteira (ex.: `12345`, mesmo valor reproduz cenas similares; `-1` ou omitido para aleatório) |

> Para o vídeo Alibaba Wan (`wan3.0-video`) e `files`/`links`, consulte **"Vídeo DashScope"**; para **[HappyWan]({{doc:happywan-video}})** (`happywan` / `happywan-prime`), consulte **"Vídeo HappyWan"**; para **[PixVerse V7]({{doc:pixverse-video}})** (`pixverse-v7-jm`), consulte **"Vídeo PixVerse"**.

#### Exemplo de Envio de Tarefa
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "doubao-seedance-2-5-260628",
    "prompt": "Abrindo grandes portas clássicas europeias para revelar um castelo fantástico acima de um mar de nuvens, vista aérea, detalhes em 4K",
    "resolution": "1080p",
    "duration": 5
  }'
```

#### Resposta do Envio (Obter Task ID)
```json
{
  "id": "video_task_abc123xyz789",
  "task_id": "video_task_abc123xyz789",
  "status": "pending",
  "message": "Task submitted successfully"
}
```

### 2. Consultar (Polling) Resultado da Tarefa
* **Caminho**: `/v1/video/generations/{task_id}` ou `/v1/tasks/{task_id}`
* **Método**: `GET`

#### Exemplo de Resposta da Consulta (Geração Concluída)
```json
{
  "id": "video_task_abc123xyz789",
  "task_id": "video_task_abc123xyz789",
  "status": "completed",
  "data": [
    {
      "url": "https://example.com/output/generated_video.mp4"
    }
  ]
}
```

### 3. Cancelar Tarefa de Vídeo
* **Caminho**: `/v1/video/generations/{task_id}` ou `/v1/tasks/{task_id}`
* **Método**: `DELETE`
* **Descrição**: Cancela uma tarefa ainda não concluída. Para o ComfyUI deste site: o valor congelado em pré-dedução só é reembolsado após o nó confirmar que a execução foi interrompida e que nenhum vídeo foi gerado; caso a geração já tenha sido concluída com sucesso, o cancelamento falha e a cobrança é aplicada normalmente. Para Volcengine Ark, use o endpoint nativo `DELETE /api/v3/contents/generations/tasks/{task_id}`

```bash
curl -X DELETE https://{{domain}}/v1/video/generations/video_task_abc123xyz789 \
  -H "Authorization: Bearer sk-your_token"
```

### 4. Especificação de Tipos para Imagens Multimodais (images)
Em "Imagem para Vídeo" ou "Vídeo com Referência Multi-Imagem", o gateway oferece uma interface multimodal flexível compatível com OpenAI. Você pode passar uma ou mais imagens via `images` (ou `image_urls`) e definir a função de cada imagem na geração de vídeo (como primeiro quadro, último quadro ou imagem de referência) de duas maneiras:

#### ① Modo de Inferência Inteligente por Quantidade (Modo Minimalista)
Se você enviar uma **lista simples de strings de URL de imagem**, o gateway inferirá automaticamente os tipos com base na quantidade de imagens fornecida:
* **Ao passar 1 imagem**: reconhecida automaticamente como o **Quadro Inicial do vídeo (First Frame / Start Frame)**.
* **Ao passar exatamente 2 imagens**: a primeira imagem é reconhecida como **Quadro Inicial** e a segunda como **Quadro Final (Last Frame / End Frame)**.
* **Ao passar 3 ou mais imagens**: todas as imagens são reconhecidas automaticamente como **Imagens de Referência Multi-Imagem (Reference Image)**.

*Exemplo de chamada:*
```json
{
  "model": "doubao-seedance-2-5-260628",
  "prompt": "Transição suave da primeira imagem para a cena em estilo clássico chinês da segunda imagem",
  "images": [
    "https://example.com/first_frame.png",
    "https://example.com/last_frame.png"
  ]
}
```

#### ② Modo de Declaração Explícita de Função (Modo Avançado)
Se quiser controlar com precisão a função de cada imagem, ou especificar uma única imagem como quadro final ou imagem de referência, passe os elementos do array como **objetos com o campo `role` (ou `type`)**:
* **Quadro inicial**: `"role": "first_frame"` ou `"role": "first"`
* **Quadro intermediário**: `"role": "middle_frame"` (modo de geração multi-keyframe, ex.: Kling 4.0)
* **Quadro final**: `"role": "last_frame"`, `"role": "last"` ou `"role": "tail"` (dê preferência a `"last_frame"`)
* **Imagem de referência**: `"role": "refer_image"` ou `"role": "reference_image"`

*Exemplo de chamada:*
```json
{
  "model": "doubao-seedance-2-5-260628",
  "prompt": "Um husky correndo",
  "images": [
    {
      "url": "https://example.com/dog_reference.png",
      "role": "reference_image"
    }
  ]
}
```
Envie os parâmetros seguindo as convenções de `role` acima.
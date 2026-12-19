# Geração de Vídeo Vidu

O modelo principal do Vidu `viduq4-preview` é especializado em geração de alta definição de **imagem para vídeo (orientado pelo primeiro quadro) e vídeo por referência de múltiplos sujeitos/áudio (reference2video)**.

Ambas as rotas de protocolo são totalmente suportadas na plataforma:
* **Protocolo Compatível com OpenAI**: Envio `POST /v1/video/generations`, Consulta `GET /v1/video/generations/{task_id}`;
* **Protocolo Nativo Oficial Vidu**: Envio `POST /ent/v2/img2video`, `POST /ent/v2/reference2video`, Consulta `GET /ent/v2/tasks/{id}/creations`.

> [!NOTE]
> **Limites de Capacidade do Modelo**:
> O `viduq4-preview` é dedicado à geração de alta qualidade por imagem e referência de sujeito, e **não suporta texto para vídeo puro (text2video) nem geração por quadros inicial e final (start-end2video)**.
> * Ao enviar uma requisição, pelo menos 1 URL de imagem de referência deve ser informada em `images`;
> * Para usar texto para vídeo puro ou transições com quadros inicial e final, selecione modelos Vidu compatíveis com esses recursos (como `viduq2`) e chame os endpoints correspondentes (`POST /ent/v2/text2video` ou `POST /ent/v2/start-end2video`).

---

## 1. Exemplos de Código para Envio de Tarefa de Vídeo (POST)

* **HTTP Method**: `POST`
* **Cabeçalho de Autenticação**: `Authorization: Bearer sk-your_token_here`
* **Content-Type**: `application/json`

### A. Imagem para Vídeo Clássica (Orientada pelo Primeiro Quadro)
Forneça 1 imagem como quadro inicial; o modelo gera movimentos naturais e realistas e movimentos de câmera com base no prompt.

**Chamada na Interface Compatível com OpenAI:**
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "viduq4-preview",
    "prompt": "A garota na imagem vira a cabeça e sorri suavemente com a brisa soprando em seus cabelos, sombras de árvores balançando, iluminação cinematográfica realista",
    "images": [
      "https://example.com/girl_portrait.png"
    ],
    "resolution": "1080p",
    "ratio": "16:9",
    "duration": 5,
    "generate_audio": true
  }'
```

**Chamada no Endpoint Nativo Oficial Vidu:**
```bash
curl -X POST https://{{domain}}/ent/v2/img2video \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "viduq4-preview",
    "prompt": "A garota na imagem vira a cabeça e sorri suavemente com a brisa soprando em seus cabelos, sombras de árvores balançando, iluminação cinematográfica realista",
    "images": [
      "https://example.com/girl_portrait.png"
    ],
    "resolution": "1080p",
    "aspect_ratio": "16:9",
    "duration": 5,
    "audio": true
  }'
```

### B. Vídeo por Referência de Múltiplos Sujeitos e Entrada de Áudio (reference2video)
Suporta 1 ou mais imagens de referência de sujeito/personagem e entradas de áudio de referência via `audios` (compatível com OpenAI) ou `sounds` (nativo Vidu) para guiar ações e atmosfera sonora.

**Chamada na Interface Compatível com OpenAI:**
```bash
curl -X POST https://{{domain}}/v1/video/generations \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "viduq4-preview",
    "prompt": "Usando o personagem principal da imagem 1 praticando esgrima em uma floresta de bambus clássica, movimentos precisos e fluidos acompanhando o ritmo da música de fundo",
    "images": [
      "https://example.com/character_ref.png"
    ],
    "audios": [
      "https://example.com/bgm_soundtrack.mp3"
    ],
    "duration": 5,
    "resolution": "1080p"
  }'
```

**Chamada no Endpoint Nativo Oficial Vidu:**
```bash
curl -X POST https://{{domain}}/ent/v2/reference2video \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "viduq4-preview",
    "prompt": "Usando o personagem principal da imagem 1 praticando esgrima em uma floresta de bambus clássica, movimentos precisos e fluidos acompanhando o ritmo da música de fundo",
    "images": [
      "https://example.com/character_ref.png"
    ],
    "sounds": [
      "https://example.com/bgm_soundtrack.mp3"
    ],
    "duration": 5,
    "resolution": "1080p",
    "off_peak": true
  }'
```

---

## 2. Polling de Resultados da Tarefa (GET)

* **Endpoint Nativo Oficial de Consulta**: `/ent/v2/tasks/{id}/creations`
* **Endpoint de Consulta Compatível com OpenAI**: `/v1/video/generations/{task_id}` ou `/v1/tasks/{task_id}`

### Exemplo de Chamada
```bash
curl -X GET https://{{domain}}/ent/v2/tasks/1250000000-vidu999/creations \
  -H "Authorization: Bearer sk-your_token_here"
```

---

## 3. Dicionário Completo de Parâmetros

| Parâmetro OpenAI | Parâmetro Oficial Vidu | Tipo | Obrigatório | Padrão | Descrição e Limites |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `model` | `model` | `string` | **Sim** | - | Nome do modelo de geração de vídeo, ex.: `viduq4-preview`. |
| `images` / `image_urls` | `images` | `array` | **Sim** | - | Array de URLs de imagem de referência. 1 para o quadro inicial (`img2video`); 1 ou mais para referências de sujeito (`reference2video`). (Obs.: `viduq4-preview` não suporta quadros inicial e final). |
| `prompt` | `prompt` | `string` | Não | - | Texto descrevendo movimento visual e movimentos de câmera. |
| `audios` | `sounds` | `array` | Não | - | Array de URLs de áudio de referência (exclusivo de `reference2video`). |
| `resolution` | `resolution` | `string` | Não | `"540p"` | Resolução do vídeo: `"540p"`, `"720p"`, `"1080p"`. |
| `ratio` | `aspect_ratio` | `string` | Não | `"16:9"` | Proporção do vídeo: `"16:9"`, `"9:16"`, `"1:1"`. |
| `duration` | `duration` | `integer` | Não | `5` | Duração em segundos: suporta 3, 5, 8 etc. |
| `generate_audio` | `audio` | `boolean` | Não | `false` | `true` gerar áudio e trilha / `false` mudo. |
| - | `off_peak` | `boolean` | Não | `false` | `true` ativar geração fora de pico (menor custo) / `false` fila normal prioritária. |
| `seed` | `seed` | `integer` | Não | - | Semente aleatória inteira (`0` ou omitido para aleatório; mesmo valor reproduz resultado). |

---

## 4. Exemplos de Resposta (200 OK)

* **Resposta Oficial de Envio de Tarefa (POST)**:
```json
{
  "task_id": "1250000000-vidu999",
  "type": "img2video",
  "state": "created",
  "model": "viduq4-preview",
  "prompt": "A garota na imagem vira a cabeça e sorri...",
  "duration": 5,
  "created_at": "2026-10-12T11:24:00.000Z"
}
```

* **Resposta Oficial de Consulta (Concluída) (GET)**:
```json
{
  "id": "1250000000-vidu999",
  "type": "img2video",
  "state": "success",
  "err_code": "",
  "err_msg": "",
  "creations": [
    {
      "id": "1250000000-vidu999_0",
      "url": "https://example.com/output/vidu_video.mp4",
      "cover_url": "https://example.com/output/vidu_cover.jpg"
    }
  ]
}
```

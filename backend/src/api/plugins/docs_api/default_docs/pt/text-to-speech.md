# API de Texto para Fala (Text-to-Speech)

Endpoint de síntese de voz compatível com o padrão OpenAI: `POST /v1/audio/speech`.

### 1. Síntese de voz
* **Caminho**: `/v1/audio/speech`
* **Método**: `POST`
* **Autenticação**: `Authorization: Bearer sk-your_token`

#### Parâmetros da requisição
| Parâmetro | Tipo | Obrigatório | Descrição |
| :--- | :--- | :--- | :--- |
| `model` | `string` | Sim | Nome do modelo TTS, ex. `tts-1`, `tts-1-hd`, `gpt-4o-mini-tts` (também compatível com modelos de áudio integrados de outros provedores) |
| `input` | `string` | Sim | Texto a ser sintetizado em fala; o limite de caracteres varia conforme o modelo |
| `voice` | `string` | Sim | Identificador de voz: vozes padrão OpenAI (`alloy`, `echo`, `fable`, `onyx`, `nova`, `shimmer`, `ash`, `coral`, `sage`) ou ID de voz do provedor |
| `response_format` | `string` | Não | Formato do áudio de saída: `mp3` (padrão), `opus`, `aac`, `flac`, `wav`, `pcm` |
| `speed` | `number` | Não | Multiplicador de velocidade (faixa padrão OpenAI `0.25`–`4.0`, padrão `1.0`) |
| `instructions` | `string` | Não | Opcional, instruções de estilo/tom em linguagem natural (para modelos compatíveis como `gpt-4o-mini-tts`) |

#### Exemplo de chamada
```bash
curl -X POST https://{{domain}}/v1/audio/speech \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -o output.mp3 \
  -d '{
    "model": "tts-1",
    "input": "Olá, bem-vindo ao serviço unificado de texto para fala.",
    "voice": "alloy",
    "response_format": "mp3",
    "speed": 1.0
  }'
```

> [!NOTE]
> Este endpoint retorna um fluxo de áudio binário bruto (`Content-Type` definido como `audio/mpeg` ou o MIME correspondente), pronto para ser salvo diretamente em arquivo.

> [!TIP]
> Exemplos e parâmetros dos modelos de áudio Doubao (`doubao-seed-audio-1-5-261128`, `doubao-seed-tts-3.0`, `seed-tts-2.0`, `seed-audio-1.0`) em **[Doubao Áudio e TTS]({{doc:volc-audio}})**.
> Exemplos e parâmetros dos modelos de áudio Qwen (`qwen-audio-3.1-tts-flash`, `plus`, `next`) em **[Áudio e TTS Qwen]({{doc:qwen-audio}})**.

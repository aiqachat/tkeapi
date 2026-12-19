# Áudio e TTS Qwen

Endpoints compatíveis com OpenAI (áudio binário) e nativos Alibaba DashScope (JSON completo). [Documentação oficial](https://help.aliyun.com/zh/model-studio/qwen-tts)

## Referência rápida de modelos e rotas

| Modelo | Recursos | Compatível OpenAI (Binário) | Nativo DashScope (JSON) | Especificações | Cobrança |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `qwen-audio-3.1-tts-flash` | TTS rápido, `instructions` | `POST /v1/audio/speech` | `POST /api/v1/services/audio/tts/SpeechSynthesizer` | Vozes 3.1; `mp3`/`wav`/`pcm`; `16000`/`24000`/`48000` | Tokens entrada/saída |
| `qwen-audio-3.1-tts-plus` | TTS expressivo, `instructions` | `POST /v1/audio/speech` | `POST /api/v1/services/audio/tts/SpeechSynthesizer` | Igual acima | Caracteres (não-ASCII=2, ASCII=1) |
| `qwen-audio-3.1-tts-next` | Geração de áudio (diálogos/SFX/ambiente estéreo/≤3 ref.) | `POST /v1/audio/speech` | `POST /api/v1/services/audio/tts/SpeechSynthesizer` | Sem voz fixa; `wav`/`mp3`/`pcm`; `24000`/`48000`; 1/2ch | Tokens entrada/saída |

> [!TIP]
> Áudio binário direto: `POST /v1/audio/speech`; JSON nativo (`request_id`/`output.audio`/`usage`) ou SDK DashScope: `/api/v1/services/audio/tts/SpeechSynthesizer`. Auth: `Authorization: Bearer sk-your_token`.

---

## 1. Síntese de Voz 3.1 (`qwen-audio-3.1-tts-flash` / `plus`)

### Compatível OpenAI (`POST /v1/audio/speech`)
```bash
curl -X POST https://{{domain}}/v1/audio/speech \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" -o output.mp3 \
  -d '{
    "model": "qwen-audio-3.1-tts-flash",
    "input": "Olá, bem-vindo ao Qwen TTS 3.1.",
    "voice": "longanhuan_v3.1",
    "response_format": "mp3",
    "sample_rate": 24000,
    "instructions": "Tom caloroso e natural, ritmo moderado"
  }'
```
* Troque para `qwen-audio-3.1-tts-plus` para maior expressividade; sem `voice` ou com vozes OpenAI/Doubao retorna a `longanhuan_v3.1`; padrão `mp3`/`24000`.

### Nativo DashScope (`POST /api/v1/services/audio/tts/SpeechSynthesizer`)
```bash
curl -X POST https://{{domain}}/api/v1/services/audio/tts/SpeechSynthesizer \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "qwen-audio-3.1-tts-flash",
    "input": { "text": "Olá, bem-vindo ao Qwen TTS 3.1.", "voice": "longanhuan_v3.1", "format": "mp3", "sample_rate": 24000, "instructions": "Tom caloroso e natural, ritmo moderado" }
  }'
```
* Repassa JSON nativo (`request_id`, `output.audio.url`/`data`, `usage`); `plus` prioriza `usage.characters` (não-ASCII=**2**, ASCII=**1**).

---

## 2. Geração de Áudio (`qwen-audio-3.1-tts-next`)

Gera diálogos multi-falantes, ambiente estéreo e efeitos sonoros (≤3 áudios de referência opcionais).

### Compatível OpenAI (`POST /v1/audio/speech`)
```bash
curl -X POST https://{{domain}}/v1/audio/speech \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" -o scene.wav \
  -d '{
    "model": "qwen-audio-3.1-tts-next",
    "input": "Café chuvoso à noite, @voice1 diz com carinho: Quanto tempo. Um piano suave começa.",
    "audio_urls": ["https://example.com/voice.wav"],
    "response_format": "wav",
    "sample_rate": 48000,
    "channels": 2
  }'
```
* `audio_urls` opcional (≤3); padrão `wav`/`48000`/`channels: 2` (estéreo, `1` mono opcional).

### Nativo DashScope (`POST /api/v1/services/audio/tts/SpeechSynthesizer`)
```bash
curl -X POST https://{{domain}}/api/v1/services/audio/tts/SpeechSynthesizer \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "qwen-audio-3.1-tts-next",
    "input": {
      "text_prompt": "Rua chuvosa, @voice1 pergunta calmo: Plano confirmado? @voice2 sorri: Revisado, lançamos amanhã.",
      "references": [{ "audio_url": "https://example.com/a.wav" }, { "audio_url": "https://example.com/b.wav" }],
      "format": "wav", "sample_rate": 48000, "channels": 2
    }
  }'
```
* Converte automaticamente `@音频1`–`@音频3` para `@voice1`–`@voice3` e adiciona `@voiceN` no início se omitido com áudios de referência.

---

## 3. Referência Rápida de Vozes

Apenas para `flash`/`plus` (`next` guiado por prompt ou `references`). Catálogo abaixo abre **Qwen 3.1** por padrão (busca, cópia, prévia).

| Categoria | Vozes populares (clique para copiar) |
| :--- | :--- |
| **Chinês feminino** | Longanhuan `longanhuan_v3.1` · Longanqian `longanqian_v3.1` · Longanlingxin `longanlingxin_v3.1` · Longanfengyue `longanfengyue_v3.1` · Longanyun `longanyun_v3.1` |
| **Chinês masculino** | Xunanchuan `xunanchuan_v3.1` · Longanran `longanran_v3.1` · Longanyang `longanyang_v3.1` |
| **Inglês / Multilíngue** | Beth `beth_v3.1` · Betty `betty_v3.1` · Cally `cally_v3.1` |

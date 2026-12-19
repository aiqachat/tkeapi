# Áudio e TTS Doubao

Suporta rotas compatíveis com OpenAI (áudio binário) e nativas da Volcengine (JSONL/SSE/JSON). [Docs Áudio 1.5](https://docs.volcengine.com/docs/ark/generate-audio-api?lang=zh) · [Docs 3.0](https://docs.volcengine.com/docs/doubao-voice/seed-tts-3-0-http-streaming?lang=zh) · [Docs 2.0](https://www.volcengine.com/docs/6561/1598757)

## Modelos e rotas

| Modelo | Recursos | OpenAI (Binário) | Nativo Volcengine | Vozes / Formato / Velocidade | Cobrança |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `doubao-seed-audio-1-5-261128` (Rec. Áudio Gen) | ≤6 min, ref. áudio/imagem/vídeo, separação de faixas (≤6), dublagem 30 idiomas | `POST /v1/audio/speech` | `POST /api/v3/contents/generations` (JSON) | 2.0 `speaker://` (≤6); `wav`/`mp3`/`pcm`/`ogg_opus`; `-50`–`100` | `usage.duration_ms` (4 tarifas/min) |
| `doubao-seed-tts-3.0` (Rec.) | 100+ idiomas/dialetos, emoção, `instructions`, timestamps | `POST /v1/audio/speech` | `POST /api/v3/text-to-speech/{voice_id}/streaming` (JSONL) | **Só 3.0**; `mp3`/`ogg_opus`/`pcm`; `0.5`–`2.0` | Caracteres (Han=2, outros=1) |
| `seed-tts-2.0` | Multilíngue clássico, SSE/Chunked, `mix_speaker` | `POST /v1/audio/speech` | `POST /api/v3/tts/unidirectional/sse` (SSE)<br>`POST /api/v3/tts/unidirectional` (Chunked) | Vozes 2.0; `mp3`/`wav`/`pcm`/`ogg_opus`; `-50`–`100` | `usage.text_words` |
| `seed-audio-1.0` | Diálogos/SFX/ambiente (≤120s), ref. imagem/áudio | `POST /v1/audio/speech` | `POST /api/v3/tts/create` (JSON) | `speaker` 2.0 opc. (citar `@音频N`); igual | Segundos `original_duration` |

> [!TIP]
> Use `POST /v1/audio/speech` para áudio binário pronto; `/api/v3/...` para SDK Volcengine, `alignment` ou JSON bruto. Auth: `Authorization: Bearer sk-...` ou `X-Api-Key: sk-...` (`X-Api-Key` preferido no 2.0 nativo).

---

## 1. Geração de Áudio 1.5 (`doubao-seed-audio-1-5-261128`)

Endpoint síncrono da Volcengine Ark para **texto para áudio, referência multimodal (áudio/imagem/vídeo), separação de faixas (≤6) e dublagem de vídeo (30 idiomas)** (até 6 min, 10.000 caracteres).

### Chamada rápida compatível com OpenAI (`POST /v1/audio/speech`)
```bash
curl -X POST https://{{domain}}/v1/audio/speech \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" -o scene.wav \
  -d '{
    "model": "doubao-seed-audio-1-5-261128",
    "input": "Female narrator (@音频1): [0.5s:5.0s] Welcome to Doubao Seed Audio 1.5.",
    "voice": "zh_female_vv_uranus_bigtts",
    "response_format": "wav",
    "sample_rate": 44100,
    "watermark": false
  }'
```
* `voice` auto-prefixes `speaker://`; flat `image_url` (≤1), `audio_urls` (≤6), `video_url` (≤1), `watermark` (`true` com marca d'água / `false` sem, padrão `false`) supported. Default `wav` / `44100` Hz (`40000` removed; `ogg_opus` only `48000`).

### Volcengine Ark Nativo (`POST /api/v3/contents/generations`)
```bash
# Multimodal ref (reference_audio / reference_image / reference_video), Stem Separation (role: "separate_audio"), or Video Dubbing (role: "dubbing_video" + dubbing_config)
curl -X POST https://{{domain}}/api/v3/contents/generations \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "doubao-seed-audio-1-5-261128",
    "content": [
      { "type": "text", "text": "Use @音频1 voice with gentle rain ambience: We finally arrived." },
      { "type": "audio_url", "audio_url": { "url": "speaker://zh_female_vv_uranus_bigtts" }, "role": "reference_audio" },
      { "type": "video_url", "video_url": { "url": "https://example.com/scene.mp4" }, "role": "reference_video" }
    ],
    "output_format": "wav",
    "audio_config": { "sample_rate": 44100 },
    "include": ["video_url", "subtitles.srt"]
  }'
```
* Cobrança por `usage.duration_ms` (arredondado para segundos inteiros, por minuto; sem impacto de velocidade; 0 em falha): Texto/Ref sem vídeo `1.00`, Ref com vídeo `6.00`, Dublagem `4.00`, Separação `0.35` CNY/min. URLs válidas por 24h.

---

## 2. Doubao Seed TTS 3.0 (`doubao-seed-tts-3.0`)

### Compatível OpenAI (`POST /v1/audio/speech`)
```bash
curl -X POST https://{{domain}}/v1/audio/speech \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" -o output.mp3 \
  -d '{
    "model": "doubao-seed-tts-3.0",
    "input": "Olá, bem-vindo ao Doubao Seed TTS 3.0.",
    "voice": "multi_female_tuanzi_v3_uranus_bigtts",
    "response_format": "mp3",
    "sample_rate": 24000,
    "speed": 1.0,
    "instructions": "suave e natural"
  }'
```
* Notas compat: `wav`→`mp3`, `pcm` sem `bit_rate`, `instructions` string/array; campos de `output_format`/`voice_settings` e `session_id`/`pronunciation_dictionary`/`watermark`/`text_normalization`/`enable_markdown_filter`/`silence_duration` aceitos na raiz.

### Nativo (`POST /api/v3/text-to-speech/{voice_id}/streaming`)
```bash
curl -X POST https://{{domain}}/api/v3/text-to-speech/multi_female_tuanzi_v3_uranus_bigtts/streaming \
  -H "X-Api-Key: sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "text": "Olá, bem-vindo ao Doubao Seed TTS 3.0.",
    "model_id": "doubao-seed-tts-3.0",
    "language_code": "auto",
    "output_format": { "format": "mp3", "sample_rate": 24000, "bit_rate": 64000 },
    "voice_settings": { "speed": 1.0, "volume": 1.0, "pitch": 0, "instructions": ["suave e natural"] },
    "enable_subtitle": true
  }'
```
* Repassa stream JSONL (`ready`/`audio` Base64/`alignment`/`final`); `{"event":"error",...}` reembolsa automaticamente a custo zero.

| Parâmetro | Obrig. | Descrição |
| :--- | :--- | :--- |
| `voice_id` (caminho)/`voice` | **Sim** | ID voz 3.0 ou clonada (1.0/2.0 sem suporte) |
| `text` / `input` | **Sim*** | Texto (≤10.000 car., tags de emoção); exclusivo com `ssml` no nativo |
| `ssml` | Não | SSML na rota nativa (exclusivo com `text`) |
| `model_id` / `model` | Não* | Obrigatório em `/v1/audio/speech` (`doubao-seed-tts-3.0`); opcional no nativo (mesmo padrão) |
| `language_code` | Não | Idioma/dialeto, padrão `auto` (ex. `zh-CN-x-sichuan`) |
| `output_format` | Não | `format` (`mp3`/`ogg_opus`/`pcm`), `sample_rate` (`48000` `ogg_opus`, padrão `24000`), `bit_rate` (`64000`/`160000`) |
| `voice_settings` | Não | `speed`/`volume` (`0.5`–`2.0`), `pitch` (`-12`–`12`), `instructions` (array), `similarity_boost`, `dialect_boost` |
| `enable_subtitle` | Não | `true` emitir timestamps `alignment` / `false` não emitir (padrão `false`, apenas JSONL nativo) |

> [!NOTE]
> **Contagem 3.0**: Han/Kanji = **2**, outros = **1**. Ex.: `你好，world!` = **11**, `日本のアニメ` = **8**.

---

## 3. Doubao TTS 2.0 (`seed-tts-2.0`)

### Compatível OpenAI (`POST /v1/audio/speech`)
```bash
curl -X POST https://{{domain}}/v1/audio/speech \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" -o output.mp3 \
  -d '{
    "model": "seed-tts-2.0",
    "input": "Olá, bem-vindo ao Doubao TTS 2.0.",
    "voice": "zh_female_vv_uranus_bigtts",
    "response_format": "mp3",
    "sample_rate": 24000,
    "speed": 0
  }'
```
* `speed` mapeia para `audio_params.speech_rate` (`-50`–`100`, `0` normal, `100`=2x, `-50`=0.5x); `mix_speaker` suportado.

### Nativo (`SSE` / `Chunked`)
* **Caminhos**: `POST /api/v3/tts/unidirectional/sse` (SSE) ou `/api/v3/tts/unidirectional` (Chunked); modelo via `X-Api-Resource-Id` ou `model`.
```bash
curl -X POST https://{{domain}}/api/v3/tts/unidirectional/sse \
  -H "X-Api-Key: sk-your_token" \
  -H "X-Api-Resource-Id: seed-tts-2.0" \
  -H "Content-Type: application/json" \
  -d '{
    "user": { "uid": "demo_user" },
    "req_params": {
      "text": "Olá, bem-vindo ao Doubao TTS 2.0.",
      "speaker": "zh_female_vv_uranus_bigtts",
      "audio_params": { "format": "mp3", "sample_rate": 24000, "speech_rate": 0 }
    }
  }'
```
* Repassa frames JSON nativos (`code: 0/3000` Base64 `data`, `code: 20000000` fim com `usage.text_words`).

---

## 4. Geração de Áudio 1.0 (`seed-audio-1.0`)

Diálogos, SFX ou ambiente (≤120s), cobrado por segundos `original_duration` (independe de `speech_rate`).

### Compatível OpenAI (`POST /v1/audio/speech`)
```bash
curl -X POST https://{{domain}}/v1/audio/speech \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" -o scene.mp3 \
  -d '{
    "model": "seed-audio-1.0",
    "input": "Locutora A (voz suave) 声音@音频1\nSob chuva leve, A sussurra: Finalmente chegamos.",
    "voice": "zh_female_vv_uranus_bigtts",
    "response_format": "mp3",
    "sample_rate": 44100,
    "speech_rate": 0, "loudness_rate": 0, "pitch_rate": 0
  }'
```
* Notas compat: `voice` opcional; `image_url` (≤1) ou `audio_urls` (≤3), imagem exclusiva com voz/áudio (`400`).

### Nativo (`POST /api/v3/tts/create`)
```bash
curl -X POST https://{{domain}}/api/v3/tts/create \
  -H "X-Api-Key: sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "seed-audio-1.0",
    "text_prompt": "Locutora A (voz suave) 声音@音频1\nSob chuva leve, A sussurra: Finalmente chegamos.",
    "references": [{ "speaker": "zh_female_vv_uranus_bigtts" }],
    "audio_config": { "format": "mp3", "sample_rate": 44100, "speech_rate": 0, "loudness_rate": 0, "pitch_rate": 0 }
  }'
```

| Parâmetro | Obrig. | Descrição |
| :--- | :--- | :--- |
| `model` | **Sim** | `seed-audio-1.0` (ou cabeçalho `X-Api-Resource-Id`) |
| `text_prompt` | **Sim** | Prompt (≤3000 car.); **citar cada `speaker`/áudio de `references` em ordem como `@音频1`–`@音频3`** |
| `references` | Não | `{"speaker":"..."}`, `{"image_url":"..."}` (`image_bytes`, ≤1), `{"audio_url":"..."}` (`audio_data`, ≤3); **imagem exclusiva com `speaker`/áudio** (`400`) |
| `audio_config` | Não | `format` (`mp3`/`wav`/`pcm`/`ogg_opus`), `sample_rate` (`48000` `ogg_opus`, `40000` `wav`/`pcm`, `44100` `mp3`), `speech_rate`/`loudness_rate` (`-50`–`100`), `pitch_rate` (`-12`–`12`) |

* Repassa JSON bruto (`audio` Base64 e/ou `url` temporária, `original_duration`, `duration`).

### Atenção: Vincular `references` com `@音频N` (Multi-locutor)
Enviar `speaker`/áudio sem citar `@音频N` retorna `55001309: audio generate internal error`; cite 1-para-1 na ordem:
```json
{
  "model": "seed-audio-1.0",
  "text_prompt": "Locutor A (homem voz grave) 声音@音频1, Locutor B (homem voz rouca) 声音@音频2\nTelefone vibra na chuva. A pergunta: \"Proposta confirmada?\" B responde: \"Pronto para amanhã.\" Passos leves.",
  "references": [{ "speaker": "zh_male_example_speaker_1" }, { "speaker": "zh_male_example_speaker_2" }],
  "audio_config": { "format": "mp3", "sample_rate": 48000, "speech_rate": 0, "loudness_rate": 0, "pitch_rate": 0 }
}
```

---

## 5. Referência rápida de vozes

Vozes 3.0 e 1.0/2.0 são incompatíveis (IDs clonados suportados). Pesquise, copie e ouça todas as vozes abaixo.

| Modelo | Vozes populares |
| :--- | :--- |
| **TTS 3.0 (ZH)** | Tuanzi `multi_female_tuanzi_v3_uranus_bigtts` · Xiaotian `multi_male_taocheng_v3_uranus_bigtts` · Yunzhou `multi_male_m191_v3_uranus_bigtts` |
| **TTS 3.0 (Dialeto/EN)** | Cantonês `multi_male_cantonesemalevoicedb_3_v3_uranus_bigtts` · Sichuan `multi_female_sichuandialectfemalevoicedb_3_v3_uranus_bigtts` · Jamie `multi_male_jamie_v3_uranus_bigtts` |
| **TTS 2.0 / Áudio 1.0 / 1.5** | Vivi `zh_female_vv_uranus_bigtts` · Xiaohe `zh_female_xiaohe_uranus_bigtts` · Ahu `zh_male_wennuanahu_uranus_bigtts` · Xiaoming `zh_male_jieshuoxiaoming_uranus_bigtts` |

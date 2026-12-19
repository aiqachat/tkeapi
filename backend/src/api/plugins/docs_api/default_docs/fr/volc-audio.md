# Audio & TTS Doubao

Compatible OpenAI (audio binaire) et routes natives Volcengine (JSONL/SSE/JSON). [Docs Audio 1.5](https://docs.volcengine.com/docs/ark/generate-audio-api?lang=zh) · [Docs 3.0](https://docs.volcengine.com/docs/doubao-voice/seed-tts-3-0-http-streaming?lang=zh) · [Docs 2.0](https://www.volcengine.com/docs/6561/1598757)

## Modèles & routes

| Modèle | Capacités | OpenAI (Binaire) | Natif Volcengine | Voix / Format / Vitesse | Facturation |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `doubao-seed-audio-1-5-261128` (Rec. Audio Gen) | ≤6 min, réf. audio/image/vidéo, séparation de pistes (≤6), doublage 30 langues | `POST /v1/audio/speech` | `POST /api/v3/contents/generations` (JSON) | 2.0 `speaker://` (≤6) ; `wav`/`mp3`/`pcm`/`ogg_opus` ; `-50`–`100` | `usage.duration_ms` (4 tarifs/min) |
| `doubao-seed-tts-3.0` (Rec.) | 100+ langues/dialectes, balises émotion, `instructions`, horodatages | `POST /v1/audio/speech` | `POST /api/v3/text-to-speech/{voice_id}/streaming` (JSONL) | **3.0 seul.** ; `mp3`/`ogg_opus`/`pcm` ; `0.5`–`2.0` | Caractères (Han=2, autres=1) |
| `seed-tts-2.0` | Multilingue classique, SSE/Chunked, `mix_speaker` | `POST /v1/audio/speech` | `POST /api/v3/tts/unidirectional/sse` (SSE)<br>`POST /api/v3/tts/unidirectional` (Chunked) | Voix 2.0 ; `mp3`/`wav`/`pcm`/`ogg_opus` ; `-50`–`100` | `usage.text_words` amont |
| `seed-audio-1.0` | Dialogues/SFX/ambiances (≤120s), réf. image/audio | `POST /v1/audio/speech` | `POST /api/v3/tts/create` (JSON) | `speaker` 2.0 opt. (`@音频N` requis) ; idem | Secondes `original_duration` |

> [!TIP]
> Utilisez `POST /v1/audio/speech` pour un fichier audio direct ; `/api/v3/...` pour les SDK Volcengine, horodatages `alignment` ou JSON brut. Auth : `Authorization: Bearer sk-...` ou `X-Api-Key: sk-...` (`X-Api-Key` conseillé en 2.0 natif).

---

## 1. Génération Audio 1.5 (`doubao-seed-audio-1-5-261128`)

Point de terminaison synchrone Volcengine Ark pour **texte-vers-audio, référence multimodale (audio/image/vidéo), séparation de pistes (≤6) et doublage vidéo (30 langues)** (jusqu'à 6 min, 10 000 caractères).

### Appel rapide compatible OpenAI (`POST /v1/audio/speech`)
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
* `voice` préfixe auto `speaker://` ; supporte à plat `image_url` (≤1), `audio_urls` (≤6), `video_url` (≤1), `watermark` (`true` avec filigrane / `false` sans, défaut `false`). Défaut `wav` / `44100` Hz (`40000` retiré ; `ogg_opus` `48000` seul.).

### Volcengine Ark Natif (`POST /api/v3/contents/generations`)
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
* Facturation sur `usage.duration_ms` (arrondi à la seconde supérieure, converti en minutes ; sans effet de vitesse ; 0 en cas d'échec) : Texte/Réf sans vidéo `1.00`, Réf vidéo `6.00`, Doublage `4.00`, Séparation `0.35` CNY/min. URLs valides 24h.

---

## 2. Doubao Seed TTS 3.0 (`doubao-seed-tts-3.0`)

### Compatible OpenAI (`POST /v1/audio/speech`)
```bash
curl -X POST https://{{domain}}/v1/audio/speech \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" -o output.mp3 \
  -d '{
    "model": "doubao-seed-tts-3.0",
    "input": "Bonjour, bienvenue sur Doubao Seed TTS 3.0.",
    "voice": "multi_female_tuanzi_v3_uranus_bigtts",
    "response_format": "mp3",
    "sample_rate": 24000,
    "speed": 1.0,
    "instructions": "doux et naturel"
  }'
```
* Notes compat : `wav`→`mp3`, `pcm` sans `bit_rate`, `instructions` chaîne/tableau ; champs `output_format`/`voice_settings` et `session_id`/`pronunciation_dictionary`/`watermark`/`text_normalization`/`enable_markdown_filter`/`silence_duration` passables à plat.

### Natif (`POST /api/v3/text-to-speech/{voice_id}/streaming`)
```bash
curl -X POST https://{{domain}}/api/v3/text-to-speech/multi_female_tuanzi_v3_uranus_bigtts/streaming \
  -H "X-Api-Key: sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "text": "Bonjour, bienvenue sur Doubao Seed TTS 3.0.",
    "model_id": "doubao-seed-tts-3.0",
    "language_code": "auto",
    "output_format": { "format": "mp3", "sample_rate": 24000, "bit_rate": 64000 },
    "voice_settings": { "speed": 1.0, "volume": 1.0, "pitch": 0, "instructions": ["doux et naturel"] },
    "enable_subtitle": true
  }'
```
* Relaye le flux JSONL (`ready`/`audio` Base64/`alignment`/`final`) ; remboursement auto à coût zéro sur `{"event":"error",...}`.

| Paramètre | Requis | Description |
| :--- | :--- | :--- |
| `voice_id` (chemin)/`voice` | **Oui** | ID voix 3.0 ou clonée (1.0/2.0 non supportées) |
| `text` / `input` | **Oui*** | Texte (≤10 000 car., balises émotion) ; exclusif avec `ssml` en natif |
| `ssml` | Non | SSML en natif (exclusif avec `text`) |
| `model_id` / `model` | Non* | Requis sur `/v1/audio/speech` (`doubao-seed-tts-3.0`) ; optionnel en natif (même défaut) |
| `language_code` | Non | Langue/dialecte, défaut `auto` (ex. `zh-CN-x-sichuan`) |
| `output_format` | Non | `format` (`mp3`/`ogg_opus`/`pcm`), `sample_rate` (`48000` pour `ogg_opus`, défaut `24000`), `bit_rate` (`64000`/`160000`) |
| `voice_settings` | Non | `speed`/`volume` (`0.5`–`2.0`), `pitch` (`-12`–`12`), `instructions` (tableau), `similarity_boost`, `dialect_boost` |
| `enable_subtitle` | Non | `true` horodatages `alignment` en sortie / `false` sans sortie (défaut `false`, JSONL natif seul.) |

> [!NOTE]
> **Décompte 3.0** : Han/Kanji = **2**, autres = **1**. Ex. : `你好，world!` = **11**, `日本のアニメ` = **8**.

---

## 3. Doubao TTS 2.0 (`seed-tts-2.0`)

### Compatible OpenAI (`POST /v1/audio/speech`)
```bash
curl -X POST https://{{domain}}/v1/audio/speech \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" -o output.mp3 \
  -d '{
    "model": "seed-tts-2.0",
    "input": "Bonjour, bienvenue sur Doubao TTS 2.0.",
    "voice": "zh_female_vv_uranus_bigtts",
    "response_format": "mp3",
    "sample_rate": 24000,
    "speed": 0
  }'
```
* `speed` correspond à `audio_params.speech_rate` (`-50`–`100`, `0` normal, `100`=2x, `-50`=0.5x) ; `mix_speaker` supporté.

### Natif (`SSE` / `Chunked`)
* **Chemins** : `POST /api/v3/tts/unidirectional/sse` (SSE) ou `/api/v3/tts/unidirectional` (Chunked) ; modèle via `X-Api-Resource-Id` ou `model`.
```bash
curl -X POST https://{{domain}}/api/v3/tts/unidirectional/sse \
  -H "X-Api-Key: sk-your_token" \
  -H "X-Api-Resource-Id: seed-tts-2.0" \
  -H "Content-Type: application/json" \
  -d '{
    "user": { "uid": "demo_user" },
    "req_params": {
      "text": "Bonjour, bienvenue sur Doubao TTS 2.0.",
      "speaker": "zh_female_vv_uranus_bigtts",
      "audio_params": { "format": "mp3", "sample_rate": 24000, "speech_rate": 0 }
    }
  }'
```
* Relaye les trames JSON (`code: 0/3000` Base64 `data`, `code: 20000000` fin avec `usage.text_words`).

---

## 4. Génération Audio 1.0 (`seed-audio-1.0`)

Dialogues, effets sonores ou ambiances (≤120s), facturés selon `original_duration` en secondes (indépendant de `speech_rate`).

### Compatible OpenAI (`POST /v1/audio/speech`)
```bash
curl -X POST https://{{domain}}/v1/audio/speech \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" -o scene.mp3 \
  -d '{
    "model": "seed-audio-1.0",
    "input": "Locutrice A (voix douce) 声音@音频1\nSous la pluie, Locutrice A murmure : Nous voilà arrivés.",
    "voice": "zh_female_vv_uranus_bigtts",
    "response_format": "mp3",
    "sample_rate": 44100,
    "speech_rate": 0, "loudness_rate": 0, "pitch_rate": 0
  }'
```
* Notes compat : `voice` optionnel ; `image_url` (≤1) ou `audio_urls` (≤3), image exclusive avec voix/audio (`400`).

### Natif (`POST /api/v3/tts/create`)
```bash
curl -X POST https://{{domain}}/api/v3/tts/create \
  -H "X-Api-Key: sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "seed-audio-1.0",
    "text_prompt": "Locutrice A (voix douce) 声音@音频1\nSous la pluie, Locutrice A murmure : Nous voilà arrivés.",
    "references": [{ "speaker": "zh_female_vv_uranus_bigtts" }],
    "audio_config": { "format": "mp3", "sample_rate": 44100, "speech_rate": 0, "loudness_rate": 0, "pitch_rate": 0 }
  }'
```

| Paramètre | Requis | Description |
| :--- | :--- | :--- |
| `model` | **Oui** | `seed-audio-1.0` (ou en-tête `X-Api-Resource-Id`) |
| `text_prompt` | **Oui** | Prompt (≤3000 car.) ; **chaque `speaker`/audio dans `references` doit être cité dans l’ordre : `@音频1`–`@音频3`** |
| `references` | Non | `{"speaker":"..."}`, `{"image_url":"..."}` (`image_bytes`, ≤1), `{"audio_url":"..."}` (`audio_data`, ≤3) ; **image exclusive avec `speaker`/audio** (`400`) |
| `audio_config` | Non | `format` (`mp3`/`wav`/`pcm`/`ogg_opus`), `sample_rate` (`48000` `ogg_opus`, `40000` `wav`/`pcm`, `44100` `mp3`), `speech_rate`/`loudness_rate` (`-50`–`100`), `pitch_rate` (`-12`–`12`) |

* Relaye le JSON brut (`audio` Base64 et/ou `url` temporaire, `original_duration`, `duration`).

### Piège : Lier `references` via `@音频N` (Multi-locuteurs)
Passer `speaker`/audio sans citer `@音频N` déclenche `55001309: audio generate internal error` ; citez 1-à-1 dans l’ordre :
```json
{
  "model": "seed-audio-1.0",
  "text_prompt": "Locuteur A (homme voix grave) 声音@音频1, Locuteur B (homme voix rauque) 声音@音频2\nTéléphone qui vibre sous la pluie. A demande : « Proposition validée ? » B répond : « Tout est prêt pour demain. » Pas légers.",
  "references": [{ "speaker": "zh_male_example_speaker_1" }, { "speaker": "zh_male_example_speaker_2" }],
  "audio_config": { "format": "mp3", "sample_rate": 48000, "speech_rate": 0, "loudness_rate": 0, "pitch_rate": 0 }
}
```

---

## 5. Référence rapide des voix

Voix 3.0 et 1.0/2.0 incompatibles (IDs clonés supportés). Recherchez, copiez et écoutez toutes les voix ci-dessous.

| Modèle | Voix populaires |
| :--- | :--- |
| **TTS 3.0 (ZH)** | Tuanzi `multi_female_tuanzi_v3_uranus_bigtts` · Xiaotian `multi_male_taocheng_v3_uranus_bigtts` · Yunzhou `multi_male_m191_v3_uranus_bigtts` |
| **TTS 3.0 (Dialecte/EN)** | Cantonais `multi_male_cantonesemalevoicedb_3_v3_uranus_bigtts` · Sichuan `multi_female_sichuandialectfemalevoicedb_3_v3_uranus_bigtts` · Jamie `multi_male_jamie_v3_uranus_bigtts` |
| **TTS 2.0 / Audio 1.0 / 1.5** | Vivi `zh_female_vv_uranus_bigtts` · Xiaohe `zh_female_xiaohe_uranus_bigtts` · Ahu `zh_male_wennuanahu_uranus_bigtts` · Xiaoming `zh_male_jieshuoxiaoming_uranus_bigtts` |

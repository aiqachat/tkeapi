# Audio & TTS Qwen

Endpoints compatibles OpenAI (audio binaire) et natifs Alibaba DashScope (JSON complet). [Documentation officielle](https://help.aliyun.com/zh/model-studio/qwen-tts)

## Référence rapide des modèles et routes

| Modèle | Capacités | Compatible OpenAI (Binaire) | Natif DashScope (JSON) | Spécifications | Facturation |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `qwen-audio-3.1-tts-flash` | TTS rapide, `instructions` | `POST /v1/audio/speech` | `POST /api/v1/services/audio/tts/SpeechSynthesizer` | Voix 3.1 ; `mp3`/`wav`/`pcm` ; `16000`/`24000`/`48000` | Tokens entrée/sortie |
| `qwen-audio-3.1-tts-plus` | TTS expressif, `instructions` | `POST /v1/audio/speech` | `POST /api/v1/services/audio/tts/SpeechSynthesizer` | Idem | Caractères (non-ASCII=2, ASCII=1) |
| `qwen-audio-3.1-tts-next` | Génération audio (dialogues/SFX/ambiance stéréo/≤3 réf.) | `POST /v1/audio/speech` | `POST /api/v1/services/audio/tts/SpeechSynthesizer` | Sans voix fixe ; `wav`/`mp3`/`pcm` ; `24000`/`48000` ; 1/2ch | Tokens entrée/sortie |

> [!TIP]
> Fichier audio binaire : `POST /v1/audio/speech` ; JSON natif (`request_id`/`output.audio`/`usage`) ou SDK DashScope : `/api/v1/services/audio/tts/SpeechSynthesizer`. Auth : `Authorization: Bearer sk-your_token`.

---

## 1. Synthèse vocale 3.1 (`qwen-audio-3.1-tts-flash` / `plus`)

### Compatible OpenAI (`POST /v1/audio/speech`)
```bash
curl -X POST https://{{domain}}/v1/audio/speech \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" -o output.mp3 \
  -d '{
    "model": "qwen-audio-3.1-tts-flash",
    "input": "Bonjour, bienvenue sur Qwen TTS 3.1.",
    "voice": "longanhuan_v3.1",
    "response_format": "mp3",
    "sample_rate": 24000,
    "instructions": "Ton chaleureux et naturel, débit modéré"
  }'
```
* Passez à `qwen-audio-3.1-tts-plus` pour la version expressive ; voix absente ou OpenAI/Doubao ramenée à `longanhuan_v3.1` ; défaut `mp3`/`24000`.

### Natif DashScope (`POST /api/v1/services/audio/tts/SpeechSynthesizer`)
```bash
curl -X POST https://{{domain}}/api/v1/services/audio/tts/SpeechSynthesizer \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "qwen-audio-3.1-tts-flash",
    "input": { "text": "Bonjour, bienvenue sur Qwen TTS 3.1.", "voice": "longanhuan_v3.1", "format": "mp3", "sample_rate": 24000, "instructions": "Ton chaleureux et naturel, débit modéré" }
  }'
```
* Transmet le JSON natif (`request_id`, `output.audio.url`/`data`, `usage`) ; `plus` utilise `usage.characters` en priorité (non-ASCII=**2**, ASCII=**1**).

---

## 2. Génération audio (`qwen-audio-3.1-tts-next`)

Génère dialogues multi-locuteurs, ambiances stéréo et bruitages (≤3 audios de référence optionnels).

### Compatible OpenAI (`POST /v1/audio/speech`)
```bash
curl -X POST https://{{domain}}/v1/audio/speech \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" -o scene.wav \
  -d '{
    "model": "qwen-audio-3.1-tts-next",
    "input": "Café sous la pluie, @voice1 dit doucement : Cela fait longtemps. Un piano léger démarre.",
    "audio_urls": ["https://example.com/voice.wav"],
    "response_format": "wav",
    "sample_rate": 48000,
    "channels": 2
  }'
```
* `audio_urls` facultatif (≤3) ; défaut `wav`/`48000`/`channels: 2` (stéréo, `1` mono possible).

### Natif DashScope (`POST /api/v1/services/audio/tts/SpeechSynthesizer`)
```bash
curl -X POST https://{{domain}}/api/v1/services/audio/tts/SpeechSynthesizer \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "qwen-audio-3.1-tts-next",
    "input": {
      "text_prompt": "Rue pluvieuse, @voice1 demande calmement : Plan validé ? @voice2 sourit : Vérifié, on lance demain.",
      "references": [{ "audio_url": "https://example.com/a.wav" }, { "audio_url": "https://example.com/b.wav" }],
      "format": "wav", "sample_rate": 48000, "channels": 2
    }
  }'
```
* Convertit automatiquement `@音频1`–`@音频3` en `@voice1`–`@voice3` et préfixe `@voiceN` si omis avec des audios de référence.

---

## 3. Référence rapide des voix

Uniquement pour `flash`/`plus` (`next` piloté par prompt ou `references`). Le catalogue ci-dessous ouvre **Qwen 3.1** par défaut (recherche, copie, écoute).

| Catégorie | Voix courantes (cliquer pour copier) |
| :--- | :--- |
| **Chinois féminin** | Longanhuan `longanhuan_v3.1` · Longanqian `longanqian_v3.1` · Longanlingxin `longanlingxin_v3.1` · Longanfengyue `longanfengyue_v3.1` · Longanyun `longanyun_v3.1` |
| **Chinois masculin** | Xunanchuan `xunanchuan_v3.1` · Longanran `longanran_v3.1` · Longanyang `longanyang_v3.1` |
| **Anglais / Multilingue** | Beth `beth_v3.1` · Betty `betty_v3.1` · Cally `cally_v3.1` |

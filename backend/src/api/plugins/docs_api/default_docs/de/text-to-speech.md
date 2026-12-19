# Sprachsynthese-API (Text-to-Speech)

OpenAI-kompatibler Endpunkt für Text-zu-Sprache: `POST /v1/audio/speech`.

### 1. Sprachsynthese
* **Pfad**: `/v1/audio/speech`
* **Methode**: `POST`
* **Authentifizierung**: `Authorization: Bearer sk-your_token`

#### Anfrageparameter
| Parameter | Typ | Erforderlich | Beschreibung |
| :--- | :--- | :--- | :--- |
| `model` | `string` | Ja | TTS-Modellname, z. B. `tts-1`, `tts-1-hd`, `gpt-4o-mini-tts` (auch mit integrierten Drittanbieter-Audiomodellen kompatibel) |
| `input` | `string` | Ja | Zu synthetisierender Text; maximale Länge hängt vom jeweiligen Modell ab |
| `voice` | `string` | Ja | Stimmenkennung: OpenAI-Standardstimmen (`alloy`, `echo`, `fable`, `onyx`, `nova`, `shimmer`, `ash`, `coral`, `sage`) oder entsprechende Anbieter-Voice-ID |
| `response_format` | `string` | Nein | Audio-Ausgabeformat: `mp3` (Standard), `opus`, `aac`, `flac`, `wav`, `pcm` |
| `speed` | `number` | Nein | Sprechgeschwindigkeit (OpenAI-Standard `0.25`–`4.0`, Standard `1.0`) |
| `instructions` | `string` | Nein | Optional, Stil-/Tonanweisungen in natürlicher Sprache (für unterstützte Modelle wie `gpt-4o-mini-tts`) |

#### Aufrufbeispiel
```bash
curl -X POST https://{{domain}}/v1/audio/speech \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -o output.mp3 \
  -d '{
    "model": "tts-1",
    "input": "Hallo, willkommen beim einheitlichen Text-to-Speech-Dienst.",
    "voice": "alloy",
    "response_format": "mp3",
    "speed": 1.0
  }'
```

> [!NOTE]
> Dieser Endpunkt liefert einen rohen binären Audiostream (`Content-Type`: `audio/mpeg` bzw. passender MIME-Typ), der direkt als Audiodatei gespeichert werden kann.

> [!TIP]
> Beispiele & Parameter für Doubao-Audiomodelle (`doubao-seed-audio-1-5-261128`, `doubao-seed-tts-3.0`, `seed-tts-2.0`, `seed-audio-1.0`) siehe **[Doubao Audio & TTS]({{doc:volc-audio}})**.
> Beispiele & Parameter für Qwen-Audiomodelle (`qwen-audio-3.1-tts-flash`, `plus`, `next`) siehe **[Qwen Audio & TTS]({{doc:qwen-audio}})**.

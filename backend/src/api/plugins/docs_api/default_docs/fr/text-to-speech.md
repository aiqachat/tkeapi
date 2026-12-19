# API Synthèse vocale (Text-to-Speech)

Point de terminaison de synthèse vocale compatible OpenAI : `POST /v1/audio/speech`.

### 1. Synthèse vocale
* **Chemin** : `/v1/audio/speech`
* **Méthode** : `POST`
* **Authentification** : `Authorization: Bearer sk-your_token`

#### Paramètres de requête
| Paramètre | Type | Requis | Description |
| :--- | :--- | :--- | :--- |
| `model` | `string` | Oui | Nom du modèle TTS, ex. `tts-1`, `tts-1-hd`, `gpt-4o-mini-tts` (également compatible avec les modèles audio partenaires intégrés) |
| `input` | `string` | Oui | Texte à synthétiser en parole ; longueur maximale selon les spécifications du modèle |
| `voice` | `string` | Oui | Identifiant de voix : voix OpenAI standard (`alloy`, `echo`, `fable`, `onyx`, `nova`, `shimmer`, `ash`, `coral`, `sage`) ou ID de voix du fournisseur |
| `response_format` | `string` | Non | Format audio de sortie : `mp3` (défaut), `opus`, `aac`, `flac`, `wav`, `pcm` |
| `speed` | `number` | Non | Facteur de vitesse de parole (plage OpenAI `0.25`–`4.0`, défaut `1.0`) |
| `instructions` | `string` | Non | Optionnel, instructions de style/ton en langage naturel (modèles pris en charge tels que `gpt-4o-mini-tts`) |

#### Exemple d'appel
```bash
curl -X POST https://{{domain}}/v1/audio/speech \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -o output.mp3 \
  -d '{
    "model": "tts-1",
    "input": "Bonjour, bienvenue sur le service unifié de synthèse vocale.",
    "voice": "alloy",
    "response_format": "mp3",
    "speed": 1.0
  }'
```

> [!NOTE]
> Ce point de terminaison renvoie directement un flux audio binaire brut (`Content-Type` défini sur `audio/mpeg` ou le type MIME correspondant) enregistrable tel quel.

> [!TIP]
> Exemples et paramètres des modèles audio Doubao (`doubao-seed-audio-1-5-261128`, `doubao-seed-tts-3.0`, `seed-tts-2.0`, `seed-audio-1.0`) : voir **[Doubao Audio & TTS]({{doc:volc-audio}})**.
> Exemples et paramètres des modèles audio Qwen (`qwen-audio-3.1-tts-flash`, `plus`, `next`) : voir **[Audio & TTS Qwen]({{doc:qwen-audio}})**.

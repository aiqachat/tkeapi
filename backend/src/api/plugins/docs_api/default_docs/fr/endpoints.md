# Référence des points de terminaison ouverts

Utilisez votre clé API de la plateforme pour appeler les points de terminaison suivants :

### 1. Routes du protocole OpenAI
| Nom du point de terminaison | Chemin (Path) | Méthode | Type de protocole |
| :--- | :--- | :--- | :--- |
| Discussion OpenAI (Chat Completions) | `/v1/chat/completions` | `POST` | Compatible OpenAI |
| Responses | `/v1/responses` | `POST` | Compatible OpenAI |
| Vectorisation (Embeddings) | `/v1/embeddings` | `POST` | Compatible OpenAI |
| Génération d’images (Text2Image) | `/v1/images/generations` | `POST` | Compatible OpenAI |
| Édition d’images (Image Edit) | `/v1/images/edits` | `POST` | Compatible OpenAI |
| Soumission de tâche vidéo asynchrone | `/v1/video/generations` | `POST` | Compatible OpenAI |
| État d’une tâche vidéo asynchrone | `/v1/video/generations/{task_id}` | `GET` | Compatible OpenAI |
| Annulation d’une tâche vidéo asynchrone | `/v1/video/generations/{task_id}` | `DELETE` | Compatible OpenAI |
| Soumission de tâche 3D asynchrone | `/v1/3d/generations` | `POST` | Compatible OpenAI |
| État d’une tâche 3D asynchrone | `/v1/3d/generations/{task_id}` | `GET` | Compatible OpenAI |
| Annulation d’une tâche 3D asynchrone | `/v1/3d/generations/{task_id}` | `DELETE` | Compatible OpenAI |
| Synthèse vocale (Text-to-Speech) | `/v1/audio/speech` | `POST` | Compatible OpenAI |
| Consultation du quota disponible du jeton | `/v1/balance` | `GET` | Informations du compte |
| Current Token Logs | `/v1/logs` | `GET` | Basic API |
| Liste des modèles disponibles | `/v1/models` | `GET` | Informations du compte |

### 2. Routes Volcengine Ark (Volcengine)
| Nom du point de terminaison | Chemin (Path) | Méthode | Type de protocole |
| :--- | :--- | :--- | :--- |
| Discussion (Compatible OpenAI) | `/api/v3/chat/completions` | `POST` | Volcengine Ark |
| Réponses natives (Responses) | `/api/v3/responses` | `POST` | Volcengine Ark |
| Vectorisation multimodale (Multimodal Embeddings) | `/api/v3/embeddings/multimodal` | `POST` | Volcengine Ark |
| Génération d’images (Generations) | `/api/v3/images/generations` | `POST` | Volcengine Ark |
| Génération Audio 1.5 (Seed Audio 1.5 Sync) | `/api/v3/contents/generations` | `POST` | Volcengine Ark |
| Soumission de tâche vidéo / 3D asynchrone | `/api/v3/contents/generations/tasks` | `POST` | Volcengine Ark |
| Consultation de tâche vidéo / 3D asynchrone | `/api/v3/contents/generations/tasks/{task_id}` | `GET` | Volcengine Ark |
| Annulation de tâche vidéo / 3D asynchrone | `/api/v3/contents/generations/tasks/{task_id}` | `DELETE` | Volcengine Ark |
| Synthèse vocale 3.0 (Flux JSONL) | `/api/v3/text-to-speech/{voice_id}/streaming` | `POST` | Volcengine Ark |
| Synthèse vocale (Flux texte SSE) | `/api/v3/tts/unidirectional/sse` | `POST` | Volcengine Ark |
| Synthèse vocale (Binaire chunked) | `/api/v3/tts/unidirectional` | `POST` | Volcengine Ark |
| Génération audio (seed-audio-1.0) | `/api/v3/tts/create` | `POST` | Volcengine Ark |
| Amélioration de la qualité vidéo (Standard/Pro) | `/api/v1/tools/enhance-video` | `POST` | Volcengine MediaKit |
| Amélioration de la qualité vidéo (Rapide) | `/api/v1/tools/enhance-video-fast` | `POST` | Volcengine MediaKit |
| Amélioration de la qualité vidéo (Générative) | `/api/v1/tools/enhance-video-generative` | `POST` | Volcengine MediaKit |
| Effacement des sous-titres vidéo | `/api/v1/tools/erase-video-subtitle` | `POST` | Volcengine MediaKit |
| Consultation d’état de tâche média | `/api/v1/tasks/{task_id}` | `GET` | Volcengine MediaKit |

### 3. Routes natives d’autres fournisseurs
| Fournisseur | Nom du point de terminaison | Chemin (Path) | Méthode |
| :--- | :--- | :--- | :--- |
| Alibaba Bailian | Génération vidéo Wan (Soumission) | `/api/v1/services/aigc/video-generation/video-synthesis` | `POST` |
| Alibaba Bailian | Génération d’images Wan (Soumission) | `/api/v1/services/aigc/multimodal-generation/generation` | `POST` |
| Alibaba Bailian | Consultation de tâche asynchrone (Général) | `/api/v1/tasks/{task_id}` | `GET` |
| Alibaba Bailian | Vectorisation de texte (Embeddings) | `/compatible-mode/v1/embeddings` | `POST` |
| Alibaba Bailian | Réordonnancement de documents (Rerank) | `/compatible-api/v1/reranks` | `POST` |
| Alibaba Bailian | TTS / Génération audio (Qwen 3.1) | `/api/v1/services/audio/tts/SpeechSynthesizer` | `POST` |
| Kling AI | Texte-vers-vidéo (Natif officiel) | `/text-to-video/{model_id}` | `POST` |
| Kling AI | Image-vers-vidéo (Natif officiel) | `/image-to-video/{model_id}` | `POST` |
| Kling AI | Vidéo Omni (Natif officiel) | `/omni-video/{model_id}` | `POST` |
| Kling AI | Brouillon-vers-vidéo (Natif officiel) | `/draft-to-video/{model_id}` | `POST` |
| Kling AI | Consultation d’état de tâche (Natif officiel) | `/tasks` | `GET` |
| Google | Génération de contenu Gemini (Natif officiel) | `/v1/models/{model}:generateContent` | `POST` |
| Google | Génération en streaming Gemini (Natif officiel) | `/v1/models/{model}:streamGenerateContent` | `POST` |
| Google | Génération de contenu Gemini (v1beta) | `/v1beta/models/{model}:generateContent` | `POST` |
| Google | Génération en streaming Gemini (v1beta) | `/v1beta/models/{model}:streamGenerateContent` | `POST` |
| Google | Gemini Interactions (Natif officiel) | `/v1/interactions` | `POST` |
| Google | Gemini Interactions (v1beta) | `/v1beta/interactions` | `POST` |
| Anthropic | Messages natifs Claude | `/v1/messages` | `POST` |
| MiniMax | Messages compatibles Anthropic | `/anthropic/v1/messages` | `POST` |
| Vidu | Texte-vers-vidéo (Natif officiel) | `/ent/v2/text2video` | `POST` |
| Vidu | Image-vers-vidéo (Natif officiel) | `/ent/v2/img2video` | `POST` |
| Vidu | Vidéo par images début-fin (Natif officiel) | `/ent/v2/start-end2video` | `POST` |
| Vidu | Vidéo par référence (Natif officiel) | `/ent/v2/reference2video` | `POST` |
| Vidu | Consultation d’état de tâche (Natif officiel) | `/ent/v2/tasks/{task_id}/creations` | `GET` |
| Sand.ai (MAGI-2) | Génération vidéo (Natif officiel) | `/v2/generations` | `POST` |
| Sand.ai (MAGI-2) | Consultation d’état de tâche (Natif officiel) | `/v2/generations/{id}` | `GET` |
| Sand.ai (MAGI-2) | Génération vidéo (Compatible Ark) | `/compatible/ark/api/v3/contents/generations/tasks` | `POST` |
| Sand.ai (MAGI-2) | Consultation d’état de tâche (Compatible Ark) | `/compatible/ark/api/v3/contents/generations/tasks/{id}` | `GET` |
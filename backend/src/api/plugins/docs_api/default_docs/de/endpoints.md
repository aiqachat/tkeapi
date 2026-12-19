# Übersicht der offenen Endpunkte

Mit Ihrem Plattform-API-Schlüssel können Sie folgende Endpunkte aufrufen:

### 1. OpenAI-Protokoll-Routen
| Endpunktname | Pfad (Path) | Methode | Protokolltyp |
| :--- | :--- | :--- | :--- |
| OpenAI Chat Completions | `/v1/chat/completions` | `POST` | OpenAI-kompatibel |
| Responses | `/v1/responses` | `POST` | OpenAI-kompatibel |
| Embeddings | `/v1/embeddings` | `POST` | OpenAI-kompatibel |
| Bilderzeugung (Text2Image) | `/v1/images/generations` | `POST` | OpenAI-kompatibel |
| Bildbearbeitung (Image Edit) | `/v1/images/edits` | `POST` | OpenAI-kompatibel |
| Asynchrone Video-Aufgabe einreichen | `/v1/video/generations` | `POST` | OpenAI-kompatibel |
| Asynchronen Video-Aufgabenstatus abfragen | `/v1/video/generations/{task_id}` | `GET` | OpenAI-kompatibel |
| Asynchrone Video-Aufgabe abbrechen | `/v1/video/generations/{task_id}` | `DELETE` | OpenAI-kompatibel |
| Asynchrone 3D-Aufgabe einreichen | `/v1/3d/generations` | `POST` | OpenAI-kompatibel |
| Asynchronen 3D-Aufgabenstatus abfragen | `/v1/3d/generations/{task_id}` | `GET` | OpenAI-kompatibel |
| Asynchrone 3D-Aufgabe abbrechen | `/v1/3d/generations/{task_id}` | `DELETE` | OpenAI-kompatibel |
| Sprachsynthese (Text-to-Speech) | `/v1/audio/speech` | `POST` | OpenAI-kompatibel |
| Verfügbares Token-Kontingent abfragen | `/v1/balance` | `GET` | Kontoinformationen |
| Current Token Logs | `/v1/logs` | `GET` | Basic API |
| Liste verfügbarer Modelle | `/v1/models` | `GET` | Kontoinformationen |

### 2. Volcengine Ark (Volcengine) Routen
| Endpunktname | Pfad (Path) | Methode | Protokolltyp |
| :--- | :--- | :--- | :--- |
| Chat-Dialog (OpenAI-kompatibel) | `/api/v3/chat/completions` | `POST` | Volcengine Ark |
| Native Responses | `/api/v3/responses` | `POST` | Volcengine Ark |
| Multimodale Embeddings | `/api/v3/embeddings/multimodal` | `POST` | Volcengine Ark |
| Bilderzeugung (Generations) | `/api/v3/images/generations` | `POST` | Volcengine Ark |
| Audio-Generierung 1.5 (Seed Audio 1.5 Sync) | `/api/v3/contents/generations` | `POST` | Volcengine Ark |
| Asynchrone Video- / 3D-Aufgabe einreichen | `/api/v3/contents/generations/tasks` | `POST` | Volcengine Ark |
| Asynchrone Video- / 3D-Aufgabe abfragen | `/api/v3/contents/generations/tasks/{task_id}` | `GET` | Volcengine Ark |
| Asynchrone Video- / 3D-Aufgabe abbrechen | `/api/v3/contents/generations/tasks/{task_id}` | `DELETE` | Volcengine Ark |
| Text-to-Speech 3.0 (JSONL-Stream) | `/api/v3/text-to-speech/{voice_id}/streaming` | `POST` | Volcengine Ark |
| Sprachsynthese (SSE-Textstream) | `/api/v3/tts/unidirectional/sse` | `POST` | Volcengine Ark |
| Sprachsynthese (Chunked Binary) | `/api/v3/tts/unidirectional` | `POST` | Volcengine Ark |
| Audiogenerierung (seed-audio-1.0) | `/api/v3/tts/create` | `POST` | Volcengine Ark |
| Video-Bildqualitätsverbesserung (Standard/Pro) | `/api/v1/tools/enhance-video` | `POST` | Volcengine MediaKit |
| Video-Bildqualitätsverbesserung (Fast) | `/api/v1/tools/enhance-video-fast` | `POST` | Volcengine MediaKit |
| Video-Bildqualitätsverbesserung (Generativ) | `/api/v1/tools/enhance-video-generative` | `POST` | Volcengine MediaKit |
| Video-Untertitelentfernung | `/api/v1/tools/erase-video-subtitle` | `POST` | Volcengine MediaKit |
| Medienaufgabenstatus abfragen | `/api/v1/tasks/{task_id}` | `GET` | Volcengine MediaKit |

### 3. Native Routen weiterer Anbieter
| Anbieter | Endpunktname | Pfad (Path) | Methode |
| :--- | :--- | :--- | :--- |
| Alibaba Bailian | Wan Videoerzeugung (Einreichen) | `/api/v1/services/aigc/video-generation/video-synthesis` | `POST` |
| Alibaba Bailian | Wan Bilderzeugung (Einreichen) | `/api/v1/services/aigc/multimodal-generation/generation` | `POST` |
| Alibaba Bailian | Asynchrone Aufgabenabfrage (Allgemein) | `/api/v1/tasks/{task_id}` | `GET` |
| Alibaba Bailian | Text-Embeddings | `/compatible-mode/v1/embeddings` | `POST` |
| Alibaba Bailian | Dokument-Reranking (Rerank) | `/compatible-api/v1/reranks` | `POST` |
| Alibaba Bailian | TTS / Audio-Gen (Qwen 3.1) | `/api/v1/services/audio/tts/SpeechSynthesizer` | `POST` |
| Kling AI | Text-to-Video (Offiziell nativ) | `/text-to-video/{model_id}` | `POST` |
| Kling AI | Image-to-Video (Offiziell nativ) | `/image-to-video/{model_id}` | `POST` |
| Kling AI | Omni-Video (Offiziell nativ) | `/omni-video/{model_id}` | `POST` |
| Kling AI | Draft-to-Video (Offiziell nativ) | `/draft-to-video/{model_id}` | `POST` |
| Kling AI | Aufgabenstatusabfrage (Offiziell nativ) | `/tasks` | `GET` |
| Google | Gemini Inhaltsgenerierung (Offiziell nativ) | `/v1/models/{model}:generateContent` | `POST` |
| Google | Gemini Streaming-Generierung (Offiziell nativ) | `/v1/models/{model}:streamGenerateContent` | `POST` |
| Google | Gemini Inhaltsgenerierung (v1beta) | `/v1beta/models/{model}:generateContent` | `POST` |
| Google | Gemini Streaming-Generierung (v1beta) | `/v1beta/models/{model}:streamGenerateContent` | `POST` |
| Google | Gemini Interactions (Offiziell nativ) | `/v1/interactions` | `POST` |
| Google | Gemini Interactions (v1beta) | `/v1beta/interactions` | `POST` |
| Anthropic | Claude Native Messages | `/v1/messages` | `POST` |
| MiniMax | Anthropic-kompatible Messages | `/anthropic/v1/messages` | `POST` |
| Vidu | Text-to-Video (Offiziell nativ) | `/ent/v2/text2video` | `POST` |
| Vidu | Image-to-Video (Offiziell nativ) | `/ent/v2/img2video` | `POST` |
| Vidu | Start-End-to-Video (Offiziell nativ) | `/ent/v2/start-end2video` | `POST` |
| Vidu | Reference-to-Video (Offiziell nativ) | `/ent/v2/reference2video` | `POST` |
| Vidu | Aufgabenstatusabfrage (Offiziell nativ) | `/ent/v2/tasks/{task_id}/creations` | `GET` |
| Sand.ai (MAGI-2) | Videogenerierung (Offiziell nativ) | `/v2/generations` | `POST` |
| Sand.ai (MAGI-2) | Aufgabenstatusabfrage (Offiziell nativ) | `/v2/generations/{id}` | `GET` |
| Sand.ai (MAGI-2) | Videogenerierung (Ark-kompatibel) | `/compatible/ark/api/v3/contents/generations/tasks` | `POST` |
| Sand.ai (MAGI-2) | Aufgabenstatusabfrage (Ark-kompatibel) | `/compatible/ark/api/v3/contents/generations/tasks/{id}` | `GET` |
# 公開エンドポイント一覧

本プラットフォームの API キーを使用して、以下のエンドポイントを呼び出せます：

### 1. OpenAI プロトコルルート
| エンドポイント名 | パス (Path) | リクエストメソッド | プロトコル種別 |
| :--- | :--- | :--- | :--- |
| OpenAI チャット補完 | `/v1/chat/completions` | `POST` | OpenAI 互換 |
| Responses | `/v1/responses` | `POST` | OpenAI 互換 |
| ベクトル化 (Embeddings) | `/v1/embeddings` | `POST` | OpenAI 互換 |
| 画像生成 (Text2Image) | `/v1/images/generations` | `POST` | OpenAI 互換 |
| 画像編集 (Image Edit) | `/v1/images/edits` | `POST` | OpenAI 互換 |
| 非同期動画タスク送信 | `/v1/video/generations` | `POST` | OpenAI 互換 |
| 非同期動画タスクステータス照会 | `/v1/video/generations/{task_id}` | `GET` | OpenAI 互換 |
| 非同期動画タスクキャンセル | `/v1/video/generations/{task_id}` | `DELETE` | OpenAI 互換 |
| 非同期 3D タスク送信 | `/v1/3d/generations` | `POST` | OpenAI 互換 |
| 非同期 3D タスクステータス照会 | `/v1/3d/generations/{task_id}` | `GET` | OpenAI 互換 |
| 非同期 3D タスクキャンセル | `/v1/3d/generations/{task_id}` | `DELETE` | OpenAI 互換 |
| テキスト音声合成 (Text-to-Speech) | `/v1/audio/speech` | `POST` | OpenAI 互換 |
| トークン利用可能クォータ照会 | `/v1/balance` | `GET` | アカウント情報 |
| Current Token Logs | `/v1/logs` | `GET` | Basic API |
| 利用可能モデル一覧 | `/v1/models` | `GET` | アカウント情報 |

### 2. Volcengine Ark (火山エンジン方舟) ルート
| エンドポイント名 | パス (Path) | リクエストメソッド | プロトコル種別 |
| :--- | :--- | :--- | :--- |
| チャット補完 (OpenAI 互換) | `/api/v3/chat/completions` | `POST` | Volcengine Ark |
| ネイティブレスポンス (Responses) | `/api/v3/responses` | `POST` | Volcengine Ark |
| マルチモーダル埋め込み (Multimodal Embeddings) | `/api/v3/embeddings/multimodal` | `POST` | Volcengine Ark |
| 画像生成 (Generations) | `/api/v3/images/generations` | `POST` | Volcengine Ark |
| 音声生成 1.5 (Seed Audio 1.5 同期) | `/api/v3/contents/generations` | `POST` | Volcengine Ark |
| 非同期動画 / 3D タスク送信 | `/api/v3/contents/generations/tasks` | `POST` | Volcengine Ark |
| 非同期動画 / 3D タスク照会 | `/api/v3/contents/generations/tasks/{task_id}` | `GET` | Volcengine Ark |
| 非同期動画 / 3D タスクキャンセル | `/api/v3/contents/generations/tasks/{task_id}` | `DELETE` | Volcengine Ark |
| 音声合成 3.0（JSONL ストリーム） | `/api/v3/text-to-speech/{voice_id}/streaming` | `POST` | Volcengine Ark |
| 音声合成 (SSE テキストストリーム) | `/api/v3/tts/unidirectional/sse` | `POST` | Volcengine Ark |
| 音声合成 (Chunked バイナリ) | `/api/v3/tts/unidirectional` | `POST` | Volcengine Ark |
| 音声・効果音生成 (seed-audio-1.0) | `/api/v3/tts/create` | `POST` | Volcengine Ark |
| 動画高画質化 (Standard/Pro) | `/api/v1/tools/enhance-video` | `POST` | Volcengine MediaKit |
| 動画高画質化 (Fast) | `/api/v1/tools/enhance-video-fast` | `POST` | Volcengine MediaKit |
| 動画高画質化 (Generative) | `/api/v1/tools/enhance-video-generative` | `POST` | Volcengine MediaKit |
| 動画字幕消去 | `/api/v1/tools/erase-video-subtitle` | `POST` | Volcengine MediaKit |
| メディアタスクステータス照会 | `/api/v1/tasks/{task_id}` | `GET` | Volcengine MediaKit |

### 3. その他プロバイダーネイティブルート
| プロバイダー名 | エンドポイント名 | パス (Path) | リクエストメソッド |
| :--- | :--- | :--- | :--- |
| Alibaba Bailian | Wan 動画生成 (送信) | `/api/v1/services/aigc/video-generation/video-synthesis` | `POST` |
| Alibaba Bailian | Wan 画像生成タスク (送信) | `/api/v1/services/aigc/multimodal-generation/generation` | `POST` |
| Alibaba Bailian | 非同期タスク照会 (汎用) | `/api/v1/tasks/{task_id}` | `GET` |
| Alibaba Bailian | テキスト埋め込み | `/compatible-mode/v1/embeddings` | `POST` |
| Alibaba Bailian | ドキュメントリランク (Rerank) | `/compatible-api/v1/reranks` | `POST` |
| Alibaba Bailian | 音声合成 / 音声生成 (Qwen 3.1) | `/api/v1/services/audio/tts/SpeechSynthesizer` | `POST` |
| Kling AI | テキストから動画 (公式ネイティブ) | `/text-to-video/{model_id}` | `POST` |
| Kling AI | 画像から動画 (公式ネイティブ) | `/image-to-video/{model_id}` | `POST` |
| Kling AI | Omni 動画 (公式ネイティブ) | `/omni-video/{model_id}` | `POST` |
| Kling AI | 下書きから本番動画 (公式ネイティブ) | `/draft-to-video/{model_id}` | `POST` |
| Kling AI | タスクステータス照会 (公式ネイティブ) | `/tasks` | `GET` |
| Google | Gemini コンテンツ生成 (公式ネイティブ) | `/v1/models/{model}:generateContent` | `POST` |
| Google | Gemini ストリーミング生成 (公式ネイティブ) | `/v1/models/{model}:streamGenerateContent` | `POST` |
| Google | Gemini コンテンツ生成 (v1beta) | `/v1beta/models/{model}:generateContent` | `POST` |
| Google | Gemini ストリーミング生成 (v1beta) | `/v1beta/models/{model}:streamGenerateContent` | `POST` |
| Google | Gemini Interactions 対話 (公式ネイティブ) | `/v1/interactions` | `POST` |
| Google | Gemini Interactions 対話 (v1beta) | `/v1beta/interactions` | `POST` |
| Anthropic | Claude ネイティブメッセージ | `/v1/messages` | `POST` |
| MiniMax | Anthropic 互換 Messages | `/anthropic/v1/messages` | `POST` |
| Vidu | テキストから動画 (公式ネイティブ) | `/ent/v2/text2video` | `POST` |
| Vidu | 画像から動画 (公式ネイティブ) | `/ent/v2/img2video` | `POST` |
| Vidu | 先頭/末尾フレームから動画 (公式ネイティブ) | `/ent/v2/start-end2video` | `POST` |
| Vidu | 参照画像から動画 (公式ネイティブ) | `/ent/v2/reference2video` | `POST` |
| Vidu | タスクステータス照会 (公式ネイティブ) | `/ent/v2/tasks/{task_id}/creations` | `GET` |
| Sand.ai (MAGI-2) | 動画生成 (公式ネイティブ) | `/v2/generations` | `POST` |
| Sand.ai (MAGI-2) | タスクステータス照会 (公式ネイティブ) | `/v2/generations/{id}` | `GET` |
| Sand.ai (MAGI-2) | 動画生成 (Ark 互換) | `/compatible/ark/api/v3/contents/generations/tasks` | `POST` |
| Sand.ai (MAGI-2) | タスクステータス照会 (Ark 互換) | `/compatible/ark/api/v3/contents/generations/tasks/{id}` | `GET` |
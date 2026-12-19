# 火山引擎（方舟）(Volcengine) 原生介面說明

若用戶端已使用火山引擎（方舟）請求路徑，將 Base URL 指向本平台並使用本平台 API 金鑰即可，無需改寫為 OpenAI 格式。

### 1. 原生聊天與對話 (Chat & Responses)
* **對話端點**: `/api/v3/chat/completions`
* **原生回應端點**: `/api/v3/responses`
* **請求方式**: `POST`

支援火山引擎（方舟）Request Payload。參數規範見 [火山引擎（方舟）官方文件](https://www.volcengine.com/docs/82379/1298454)。[聊天與回應 API](https://www.volcengine.com/docs/82379/1298454)

### 2. 原生影像生成介面 (Image Generations)
* **端點**: `/api/v3/images/generations`
* **請求方式**: `POST`

推薦極速版 `doubao-seedream-5-0-flash-260915` 或精細版 `doubao-seedream-5-0-pro-260628`（均支援單圖高精度、圖層拆分 `layer_decomposition`、透明通道 `background`）。**注意：Flash 與 Pro 均僅支援單圖，不支援組圖與 `sequential_image_generation`（嚴禁設定，否則報錯）**；組圖需求請使用 `doubao-seedream-5-0-260128`。場景 Body 見「doubao-seedream 影像生成」。[圖片生成 API](https://www.volcengine.com/docs/82379/1541523)

### 3. 原生影片生成任務 (Video Studio)
* **提交任務**: `/api/v3/contents/generations/tasks` (`POST`)
* **任務狀態查詢**: `/api/v3/contents/generations/tasks/{task_id}` (`GET`)
* **取消/刪除任務**: `/api/v3/contents/generations/tasks/{task_id}` (`DELETE`)
* **列出任務歷史**: `/api/v3/contents/generations/tasks` (`GET`)

推薦 `doubao-seedance-2-5`。`content` 的 `role`：`first_frame` / `last_frame` / `reference_image` / `reference_video` / `reference_audio`。[影片生成 API](https://www.volcengine.com/docs/82379/1520757)

2.5：時長 `4`–`30` 或 `-1`；全模態使用 `omni_reference_task_type`（`auto`/`edit`/`extend`）；`output_format` 為 `mp4`/`mov`。編輯須 `ratio=adaptive` 且 `duration=-1`；首影格/延長須 `ratio=adaptive`。各場景 Body 見「Seedance 影片生成」。2.0 等舊模型見該文文末。

```json
{
  "model": "doubao-seedance-2-5",
  "content": [
    {"type": "text", "text": "參考圖中角色走在雨後街道"},
    {"type": "image_url", "image_url": {"url": "https://example.com/ref.png"}, "role": "reference_image"}
  ],
  "resolution": "720p",
  "ratio": "16:9",
  "duration": 8,
  "generate_audio": true
}
```

### 4. 語音合成與音訊生成 (TTS & Audio)
* **音訊生成 1.5（同步）**: `/api/v3/contents/generations` (`POST`) — `doubao-seed-audio-1-5-261128`，Bearer 驗證；支援文生、音/圖/影片參考、分軌（`separate_audio`）與 30 語種翻配（`dubbing_video`），依 `usage.duration_ms` 4 檔/分鐘計費（失敗免費）。
* **語音合成 3.0（JSONL 串流）**: `/api/v3/text-to-speech/{voice_id}/streaming` (`POST`) — `doubao-seed-tts-3.0`，`X-Api-Key` / Bearer；路徑指定 3.0 音色，支援 `instructions` 與時間戳，依字元計費（漢字=2，其餘=1）。
* **語音合成 2.0（SSE / Chunked）**: `/api/v3/tts/unidirectional/sse` · `/api/v3/tts/unidirectional` (`POST`) — `X-Api-Key` 驗證，`X-Api-Resource-Id` 或 `model` 指定模型，回傳 Base64 JSON 幀。
* **音訊生成 1.0（同步）**: `/api/v3/tts/create` (`POST`) — `seed-audio-1.0`，`X-Api-Key` / Bearer；`references` 音色/音訊須於 `text_prompt` 依序引用 `@音频1`–`@音频3`，圖音互斥，依 `original_duration` 秒計費。

> [!TIP]
> 直取二進位音訊請用 `/v1/audio/speech`；完整 `curl` 範例、參數表與 `@音频N` 規則見 **[豆包語音與音訊]({{doc:volc-audio}})**。

### 5. 多模態向量化介面 (Multimodal Embeddings)
* **端點**: `/api/v3/embeddings/multimodal` (`POST`)

相容火山引擎（方舟）原生 Request Payload，支援圖文多模態特徵向量擷取，閘道器對多模態 token 分布（文字 token 與圖片 token）進行高精度獨立計費。

### 6. 原生 3D 生成任務 (3D Generation)
* **提交 / 查詢 / 取消**：原生端點 `/api/v3/contents/generations/tasks`（`POST`）與 `/api/v3/contents/generations/tasks/{task_id}`（`GET`/`DELETE`）依模型類別自動路由；OpenAI 相容統一入口為 `/v1/3d/generations` 與 `/v1/3d/generations/{task_id}`。
* **支援模型**：`doubao-seed3d-2-0-260328`（單圖生 3D）、`hyper3d-gen2-260112`（文生 / 圖生 3D）、`hitem3d-2-0-251223`（圖生 / 多視圖 3D）。
* **常用參數**：`file_format`（`glb` / `obj` / `usd` / `usdz`）、`subdivision_level`（`low` / `medium` / `high`）、`seed`、`callback_url`；完成產物返回於 `content.file_url`，依 `usage.completion_tokens` 結算。

```json
{
  "model": "doubao-seed3d-2-0-260328",
  "content": [
    {"type": "image_url", "image_url": {"url": "https://example.com/object.png"}}
  ],
  "subdivision_level": "medium",
  "file_format": "glb"
}
```

> [!TIP]
> 完整 OpenAI 相容端點規範見 **[3D 生成 (3D)]({{doc:3d}})**；Seed3D、影眸 Hyper3D 與數美 Hitem3D 場景範例及完整參數表見 **[火山方舟 3D 生成]({{doc:volc-3d}})**。

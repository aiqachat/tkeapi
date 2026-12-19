# 火山 MediaKit 媒體處理增強介面

本平台深度整合了火山引擎 AI MediaKit 處理服務，提供影片畫質增強、影片智慧影格內插、細節修復及智慧字幕消除等進階媒體編輯演算法。由於影片增強處理非常耗時，任務一律採用非同步運算機制。

### 官方文件參考
參數細節與能力說明請以火山引擎官方文件為準：
* [AI MediaKit 官方文件](https://docs.volcengine.com/docs/6448/2279230?lang=zh)

### 1. 開放的媒體端點一覽
* **影片畫質增強 (標準/專業版)**: `/api/v1/tools/enhance-video` (`POST`)
* **影片畫質增強 (極速版)**: `/api/v1/tools/enhance-video-fast` (`POST`)
* **影片畫質增強 (大型模型版)**: `/api/v1/tools/enhance-video-generative` (`POST`)
* **影片字幕消除**: `/api/v1/tools/erase-video-subtitle` (`POST`)
* **任務狀態查詢 (通用)**: `/api/v1/tasks/{task_id}` (`GET`)

### 2. 影片畫質增強提交任務範例
* **路徑**: `/api/v1/tools/enhance-video`
* **請求方式**: `POST`

#### 請求 Payload 格式
```json
{
  "model": "vve-sd",
  "video_url": "https://example.com/assets/input_video.mp4",
  "mode": "standard",
  "scene": "aigc",
  "resolution": "1080p",
  "fps": 60
}
```
* `model`: 媒體處理增強預設模型名稱。例如：`vve-sd` (標準版畫質增強), `vve-pf` (專業版), `vve-ft` (極速版), `vve-gt` (大型模型增強), `vvs-er` (字幕消除), `vvs-ep` (精細字幕消除)
* `video_url`: 待處理的原影片網路位址 (須為可公開存取的直接連結)
* `resolution`: 目標超解析度，可選：`720p`, `1080p`, `2k`, `4k`
* `fps`: 目標影格率（支援補幀至 60 影格）

#### 提交回應
```json
{
  "task_id": "vve_task_1729495831000",
  "status": "pending"
}
```

### 3. 輪詢查詢影片任務結果
* **路徑**: `/api/v1/tasks/vve_task_1729495831000`
* **請求方式**: `GET`

#### 回應範例
```json
{
  "task_id": "vve_task_1729495831000",
  "status": "success",
  "result": {
    "video_url": "https://example.com/output/enhanced_video.mp4",
    "duration": 15.5,
    "resolution": "1920x1080",
    "fps": 60
  }
}
```

### 4. 媒體計費與扣費機制
火山 MediaKit 媒體任務計費歸屬於「影片」大類，採用「依時長計費 (元/秒)」的模式。扣減規則由系統設定的「火山 MediaKit 官方影片超解析度計費」計費規則決定，依據**目標解析度**與**目標影格率**進行階梯定價。僅當非同步任務執行成功（`status = "success"`）時，閘道器將根據實際處理得到的影片時長（`duration`）完成配額精確結算扣減。
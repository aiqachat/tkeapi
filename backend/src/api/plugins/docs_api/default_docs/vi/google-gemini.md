# Hướng dẫn API Gốc Google Gemini

Nếu bạn sử dụng Google SDK hoặc định dạng yêu cầu Gemini, hãy gọi theo các đường dẫn bên dưới bằng Khóa API nền tảng của bạn. [Tài liệu chính thức Gemini API](https://ai.google.dev/gemini-api/docs/generate-content/image-generation?hl=zh-cn)

### 1. Tạo văn bản (Non-stream)
* **Đường dẫn gốc chính thức**: `/v1/models/{model}:generateContent` (tương thích `/v1beta/models/{model}:generateContent`)
* **Phương thức yêu cầu**: `POST`

### 2. Tạo luồng (Streaming)
* **Đường dẫn gốc chính thức**: `/v1/models/{model}:streamGenerateContent` (tương thích `/v1beta/models/{model}:streamGenerateContent`)
* **Phương thức yêu cầu**: `POST`

#### Ví dụ dữ liệu yêu cầu (Payload) cốt lõi
```json
{
  "contents": [
    {
      "role": "user",
      "parts": [
        {
          "text": "Hãy đóng vai trợ lý du lịch cá nhân của tôi và lên lịch trình ngắm hoa anh đào 3 ngày tại Kyoto."
        }
      ]
    }
  ],
  "systemInstruction": {
    "parts": [
      {
        "text": "Bạn là một chuyên gia lập kế hoạch du lịch chuyên nghiệp với giọng điệu thân thiện và hài hước."
      }
    ]
  },
  "generationConfig": {
    "temperature": 0.4,
    "maxOutputTokens": 2000,
    "responseMimeType": "text/plain"
  }
}
```

### 3. Giao diện tương tác thống nhất Interactions (v1 / v1beta)
* **Đường dẫn gốc chính thức**: `/v1/interactions` (tương thích `/v1beta/interactions`)
* **Phương thức yêu cầu**: `POST`

Giao diện tương tác thống nhất Interactions hoàn toàn mới của Google Gemini, hỗ trợ chỉ định trực tiếp `model` (hoặc `agent`) cùng với `input` (văn bản, đa phương thức hoặc tương tác nhiều lượt), đồng thời hỗ trợ `system_instruction`, `tools`, `response_format`, v.v.

#### Ví dụ dữ liệu yêu cầu (Payload) cốt lõi
```json
{
  "model": "gemini-2.5-flash",
  "input": "Hãy giúp tôi lên lịch trình ngắm hoa anh đào 3 ngày tại Kyoto.",
  "system_instruction": "Bạn là một chuyên gia lập kế hoạch du lịch chuyên nghiệp, thân thiện và hài hước.",
  "stream": false
}
```

#### Phương thức xác thực (Chọn 1 trong 3)
* Header tiêu chuẩn: `Authorization: Bearer sk-your_token`
* Header Google: `X-Goog-Api-Key: sk-your_token`
* Tham số ở cuối URL: `?key=sk-your_token`
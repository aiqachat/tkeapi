# Hướng dẫn Tích hợp Codex và Claude Code

Đối với các ứng dụng AI Agent (như Codex, Claude Code, v.v.), hướng dẫn này giải thích chi tiết cách cấu hình giao diện hệ thống (System API), thiết lập proxy định tuyến mô hình và cấu hình truy vấn hạn mức, số dư tài khoản trong client.

---

## 1. Tích hợp Claude Code

### 1. Cấu hình Giao diện và Mô hình
* **Dòng mô hình Claude**: Hỗ trợ sử dụng giao diện tiêu chuẩn `/v1/messages`. Tham khảo hình cấu hình bên dưới:

  ![Cấu hình giao diện Messages trên Claude Code](/assets/docs/codex-claude/image1.png)

* **Các mô hình nâng cao (như GPT-5.6 / Grok-4.5)**: Khuyến nghị sử dụng giao diện `/v1/responses`. Tham khảo hình cấu hình bên dưới:

  ![Cấu hình giao diện Responses trên Claude Code](/assets/docs/codex-claude/image2.png)

  > [!TIP]
  > Trong cài đặt client, chỉ sau khi nhấp vào "Lấy danh sách mô hình" (Fetch Model List) thì menu thả xuống các mô hình khả dụng mới xuất hiện.

### 2. Cài đặt Proxy và Định tuyến
* Sau khi thêm kênh mô hình, vui lòng đảm bảo đã tích chọn và **bật proxy**:

  ![Cài đặt bật Proxy](/assets/docs/codex-claude/image3.png)

* Ngoài ra, vui lòng kiểm tra xem **định tuyến thông minh (Smart Routing)** đã được bật chưa:

  ![Kiểm tra bật định tuyến thông minh](/assets/docs/codex-claude/image4.png)

### 3. Cấu hình Truy vấn Hạn mức
Nếu cần hiển thị trực tiếp số dư và mức tiêu thụ hạn mức tài khoản giao diện hệ thống trong client, bạn có thể cấu hình hàm trích xuất (extractor) sau:

```javascript
({
  request: {
    url: "{{baseUrl}}/v1/balance",
    method: "GET",
    headers: {
      "Authorization": "Bearer {{apiKey}}"
    }
  },
  extractor: function (response) {
    if (response.success) {
      return {
        planName: "Số dư tài khoản người dùng",
        remaining: response.remain_balance,
        used: response.used_balance,
        total: (response.remain_balance + response.used_balance),
        unit: "CNY"
      };
    }
    return {
      isValid: false,
      invalidMessage: response.message || "Truy vấn thất bại"
    };
  }
})
```

---

## 2. Tích hợp Codex

### 1. Cấu hình Giao diện và Mô hình
* **Các mô hình lớn thế hệ mới như GPT-5.6 / Grok-4.5**: Khuyến nghị sử dụng giao diện `/v1/responses`. Tham khảo hình minh họa bên dưới (cần nhấp "Lấy danh sách mô hình" để hiển thị menu thả xuống):

  ![Cấu hình Codex Responses](/assets/docs/codex-claude/image5.png)

* **Các mô hình phổ thông (như DeepSeek, GLM, v.v.)**: Có thể sử dụng giao diện `/v1/chat/completions` (Chat) tiêu chuẩn. Tham khảo các ảnh chụp màn hình bên dưới:

  ![Cấu hình Codex Chat 1](/assets/docs/codex-claude/image6.png)

  ![Cấu hình Codex Chat 2](/assets/docs/codex-claude/image7.png)

> [!WARNING]
> **Lưu ý quan trọng khi tích hợp dòng mô hình Claude**:
> Các mô hình Claude trên nền tảng cũng hỗ trợ giao diện Chat; tuy nhiên, client Codex có thể truyền vào các tham số không tương thích với Claude, do đó **Codex không được dùng giao diện Chat để gọi Claude**, vui lòng chuyển sang dùng giao diện chuyên dụng của Claude.

### 2. Cấu hình Truy vấn Số dư
Tập lệnh trích xuất để truy vấn số dư tài khoản trong client Codex như sau:

```javascript
({
  request: {
    url: "{{baseUrl}}/balance",
    method: "GET",
    headers: {
      "Authorization": "Bearer {{apiKey}}"
    }
  },
  extractor: function (response) {
    if (response.success) {
      return {
        planName: "Số dư tài khoản người dùng",
        remaining: response.remain_balance,
        used: response.used_balance,
        total: (response.remain_balance + response.used_balance),
        unit: "USD"
      };
    }
    return {
      isValid: false,
      invalidMessage: response.message || "Truy vấn thất bại"
    };
  }
})
```

---

## 3. Câu hỏi Thường gặp & Lưu ý (QA)

### 1. Tại sao mức tiêu thụ bộ nhớ đệm prompt trên các Agent client lại cao?
Các Agent client như Codex và Claude Code khi gửi yêu cầu mặc định sẽ đính kèm System Prompt (lời nhắc hệ thống) và định nghĩa công cụ khá dài. Vì vậy, ngay cả khi số ký tự đầu vào/đầu ra trong một phiên ít, việc tiền tố Prompt lớn vẫn có thể tạo ra lượng tiêu thụ Prompt Token đáng kể.

![Lời nhắc hệ thống và Cơ chế bộ nhớ đệm của Agent](/assets/docs/codex-claude/image8.png)

### 2. Điều kiện kích hoạt Bộ nhớ đệm Ngữ cảnh (Context Caching)
Context Caching (bộ nhớ đệm ngữ cảnh) thường chỉ khớp và được hưởng chiết khấu cache sau **nhiều lượt hội thoại liên tiếp**; các yêu cầu đơn lẻ độc lập thường không kích hoạt cache.

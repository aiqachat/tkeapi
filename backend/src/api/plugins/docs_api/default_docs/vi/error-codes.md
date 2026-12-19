# Mã lỗi Thường gặp & Khắc phục sự cố Gateway

Khi gọi mô hình lớn qua cổng API Gateway, phản hồi thất bại bao gồm **mã trạng thái HTTP** + **nội dung lỗi JSON**. Mã HTTP bên ngoài **nhất quán** với `status_code` trong mục "Nhật ký gọi API" trên bảng điều khiển, giúp dễ dàng truy vết theo `log_id`.

---

## 1. Định dạng phản hồi lỗi thống nhất

### Chặn cục bộ tại nền tảng (Xác thực, Số dư, Giới hạn tốc độ, v.v.)

```json
{
  "error": {
    "message": "Số dư tài khoản không đủ (dưới 0.5 CNY)",
    "type": "api_error",
    "code": "402"
  }
}
```

| Trường | Mô tả |
| :--- | :--- |
| `error.message` | Nguyên nhân thất bại (lỗi từ upstream sẽ che mờ tên miền URL và khóa `sk-`) |
| `error.type` | Là `api_error` khi bị nền tảng chặn |
| `error.code` | **Chuỗi mã trạng thái HTTP** (ví dụ: `"402"`), không phải mã ngữ nghĩa OpenAI |

### Truyền thẳng từ Upstream

Khi upstream trả về JSON hợp lệ, nội dung lỗi có thể được **truyền thẳng nguyên văn** (bao gồm `type` / `code` riêng của nhà cung cấp), trong khi mã trạng thái HTTP vẫn đồng bộ với `status_code` trong nhật ký.

---

## 2. Tra cứu nhanh mã trạng thái

| HTTP | Ý nghĩa | `message` điển hình |
| :---: | :--- | :--- |
| **400** | Tham số không hợp lệ, không khớp loại mô hình, **kiểm duyệt nội dung/chặn bản quyền** | Lỗi tham số; `PolicyViolation` / `OutputVideoSensitiveContentDetected` / giới hạn bản quyền |
| **401** | Xác thực thất bại | `Missing Authorization Header` / `Invalid Bearer Token Format` / `Invalid API Key` |
| **402** | **Số dư khả dụng tài khoản không đủ** | `Số dư tài khoản không đủ...` / `Không đủ số dư` |
| **403** | Không đủ quyền (token / IP / danh sách trắng mô hình, v.v.) | `API key disabled` / `Model xxx not allowed for this token` / `Đã dùng hết hạn mức hôm nay` / `IP x.x.x.x not whitelisted` |
| **404** | Không tìm thấy mô hình, tạm thời không khả dụng hoặc không truy cập được tài nguyên bên ngoài | `Model not found: xxx`; hoặc thông báo chứa `status 404` (vd. tải ảnh đầu vào thất bại) |
| **429** | **Giới hạn tần suất hoặc giới hạn tác vụ đang xử lý** | `RPS limit exceeded` / `RPM limit exceeded` / `Số dư hiện tại thấp, quá nhiều tác vụ đang chạy, vui lòng nạp thêm` |
| **500** | Lỗi nội bộ Gateway | `Internal server error` |
| **502** | Upstream không khả dụng / kết nối thất bại | `Upstream request failed` hoặc thông báo gốc từ upstream |
| **504** | Quá thời gian chờ / ngắt kết nối Gateway | Chứa `timeout`, `gateway`, v.v. |

> **Dễ nhầm lẫn**: Số dư không đủ → **402**; kiểm duyệt nội dung/bản quyền → **400**; token không có quyền → **403**; **429** chỉ biểu thị giới hạn RPS/RPM hoặc giới hạn tác vụ đang chạy khi số dư thấp.

---

## 3. Khắc phục sự cố theo tình huống

### 400 Bad Request (Định dạng yêu cầu / Lỗi kiểu dữ liệu / Chặn nội dung)

* **Nguyên nhân**: JSON không hợp lệ, thiếu trường bắt buộc, gọi mô hình ảnh/video trên endpoint trò chuyện; hoặc bị upstream chặn do chính sách an toàn nội dung/bản quyền/nhạy cảm (ví dụ: `PolicyViolation`).
* **Khắc phục**: Kiểm tra lại `model` và đường dẫn; xác thực JSON. Với lỗi kiểm duyệt nội dung, vui lòng điều chỉnh prompt hoặc tài nguyên tham chiếu—đây **không phải** lỗi quyền của token (quyền token xem mục 403).

### 401 Unauthorized (Xác thực thất bại)

* **Nguyên nhân**: Thiếu header `Authorization`, sai định dạng Bearer, hoặc Key không tồn tại.
* **Khắc phục**: `Authorization: Bearer sk-xxx` (một khoảng trắng). Token bị vô hiệu hóa hoặc hết hạn sẽ trả về **403**.

### 402 Payment Required (Số dư không đủ)

* **Nguyên nhân**: Số dư khả dụng không đủ để chi trả khoản khấu trừ trước hoặc mức tiêu dùng tối thiểu.
* **Khắc phục**: Nạp tiền trong bảng điều khiển. Yêu cầu **GET polling / DELETE hủy** của tác vụ bất đồng bộ vẫn được cho phép khi vượt hạn mức, trong khi yêu cầu **POST gửi tác vụ** sẽ bị chặn.

### 403 Forbidden (Quyền / Hạn mức Token)

* **Nguyên nhân**:
  - Token bị vô hiệu hóa (`API key disabled`), hết hạn (`API key expired`)
  - Mô hình không nằm trong danh sách trắng của token (`Model xxx not allowed for this token`)
  - IP không nằm trong danh sách trắng (`IP x.x.x.x not whitelisted`)
  - Hạn mức ngày/tuần/tháng/tổng của token đã cạn kiệt (ví dụ: `Đã dùng hết hạn mức hôm nay`)
  - Token chuyên dụng của Trung tâm Sáng tạo được gọi bên ngoài môi trường Playground
* **Khắc phục**: Kiểm tra công tắc bật/tắt token, danh sách trắng mô hình/IP và hạn mức. Chặn kiểm duyệt nội dung/bản quyền trả về **400**, không phải 403.

### 404 Not Found (Không tìm thấy mô hình hoặc tài nguyên)

* **Nguyên nhân**: ID mô hình không tồn tại hoặc hiện không khả dụng; hoặc URL tài nguyên đầu vào (ảnh/video) không thể tải xuống (`status 404`).
* **Khắc phục**: Kiểm tra lại ID mô hình trong danh sách mô hình và đảm bảo các URL ảnh/video có thể truy cập công khai.

### 429 Too Many Requests (Giới hạn tần suất / Giới hạn tác vụ đang xử lý)

* **Nguyên nhân**: Vượt quá `rps_limit` / `rpm_limit` của token; số lượng tác vụ bất đồng bộ cùng loại đang chạy đạt giới hạn khi số dư thấp.
* **Khắc phục**: Thử lại theo cơ chế lùi lũy thừa (exponential backoff); nạp thêm số dư hoặc giảm số lượng tác vụ bất đồng bộ đồng thời.

### 500 / 502 / 504 (Lỗi Gateway hoặc Upstream)

* **502**: Upstream trả về HTTP khác 2xx hoặc kết nối thất bại; các mã nghiệp vụ không chuẩn sẽ được chuẩn hóa thành 502.
* **504**: Quá thời gian chờ kết nối hoặc tạo nội dung.
* **500**: Lỗi máy chủ tạm thời.
* **Khắc phục**: Thử lại sau và kiểm tra `error_message` trong Nhật ký gọi.

---

## 4. Lưu ý đặc biệt cho tác vụ bất đồng bộ

Đối với video và các tác vụ dài khác: khi **gửi yêu cầu và polling** thành công ở tầng truyền tải, mã HTTP có thể là **200**, kết quả nghiệp vụ thành công hay thất bại hãy xem trường `status` trong body:

```json
{
  "id": "video_task_xxx",
  "status": "failed",
  "error": { "message": "Nguyên nhân thất bại từ upstream" }
}
```

Nhật ký ghi nhận mã 4xx/5xx suy luận trong `status_code`, trong khi bản thân API polling vẫn có thể trả về 200. Vui lòng căn cứ theo `status` và nhật ký.

---

## 5. Truy vết nhật ký và Hành vi HA

1. **Nhật ký**: Mỗi yêu cầu đều ghi lại `log_id`, `status_code`, `error_message`, độ trễ và khấu trừ phí; khi khắc phục sự cố thất bại, hãy lọc theo thời gian và `log_id`, mã HTTP phải khớp với `status_code`.
2. **Trạng thái đang xử lý**: Sau khi gửi tác vụ bất đồng bộ thành công, nhật ký có thể hiển thị ngắn hạn `status_code=0` (đang xử lý) và cập nhật sang trạng thái cuối sau khi hoàn tất polling.

---

## 6. Bổ sung theo từng năng lực (Dùng chung cho các trang ví dụ)

Các tình huống sau đây cũng thường gặp trong các tài liệu thuộc mục "Ví dụ gọi API thường dùng" và được **duy trì tập trung tại đây**:

| Năng lực | Biểu hiện thường gặp | Mã tương ứng / Giải thích |
| :--- | :--- | :--- |
| **Trò chuyện** | Ngữ cảnh quá dài, tham số không hợp lệ | Upstream có thể truyền thẳng `error` kiểu OpenAI; chặn tại nền tảng vẫn là `api_error` + mã HTTP |
| **Hình ảnh** | Loại mô hình không khớp với `/v1/images/generations` | **400**; lỗi tham số nhiều ảnh/ảnh tham chiếu tương tự |
| **Ảnh Qwen** | Sai định dạng `size`, URL ảnh tham chiếu không hợp lệ | **400**; có thể viết `1024x1024`, Gateway sẽ tự động chuyển thành `1024*1024` |
| **Video (Bất đồng bộ)** | Gửi thành công nhưng polling trả về `status: failed` | Polling trả về HTTP **200**; `status_code` trong nhật ký là 4xx/5xx, xem Mục 4 |
| **Video Wan** | Dùng lẫn khung hình đầu cuối với tài nguyên tham chiếu, hoặc chỉ truyền âm thanh không có ảnh/video | **400** |
| **Video Wan** | Dùng lẫn `files` / `links` với vai trò (role) khung hình đầu cuối | **400** |
| **Video (Chặn đồng bộ)** | Số dư, giới hạn tốc độ, không có kênh | **402 / 429 / 404** giống như bảng trên |
| **Tuyến gốc** | Viết sai chính tả đường dẫn DashScope / Volcengine | **404** hoặc upstream **400**; kiểm tra lại đường dẫn và tên mô hình đã niêm yết |


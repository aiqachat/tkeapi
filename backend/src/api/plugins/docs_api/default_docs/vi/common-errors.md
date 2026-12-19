
### 5. Mã lỗi Thường gặp & Khắc phục sự cố

Mã trạng thái HTTP, định dạng nội dung lỗi và hướng dẫn khắc phục theo từng tình huống đã được **duy trì thống nhất** tại một trang chuyên biệt, tránh trùng lặp và lệch thông tin với các ví dụ gọi API.

👉 **[Mã lỗi Thường gặp & Khắc phục sự cố Gateway]({{error_codes_href}})**

**Tham khảo nhanh** (xem chi tiết tại trang chuyên biệt):

| Mã | Ý nghĩa |
| :---: | :--- |
| **400** | Tham số không hợp lệ / kiểm duyệt nội dung hoặc chặn bản quyền |
| **402** | Số dư tài khoản không đủ (**không phải** 429) |
| **429** | Giới hạn tốc độ RPS/RPM của token, hoặc quá nhiều tác vụ đang chạy khi số dư thấp |
| **403** | Quyền token / IP / mô hình (số dư xem 402; chặn nội dung xem 400) |
| **200 + `status: failed`** | Lỗi nghiệp vụ của tác vụ dài như video bất đồng bộ (thường gặp khi polling) |

Mã phản hồi HTTP khớp với `status_code` trong nhật ký gọi API trên bảng điều khiển, có thể truy vết theo `log_id`.


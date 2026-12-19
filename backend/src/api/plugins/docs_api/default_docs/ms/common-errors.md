
### 5. Kod Ralat Lazim & Penyelesaian Masalah

Kod status HTTP, format badan ralat dan penyelesaian masalah mengikut senario telah **diselenggara secara berpusat** pada halaman khusus bagi mengelakkan ketidaksegerakan dengan contoh panggilan lain.

👉 **[Kod Ralat Lazim Gerbang & Penyelesaian Masalah]({{error_codes_href}})**

**Rujukan Pantas** (butiran di halaman khusus):

| Kod | Maksud |
| :---: | :--- |
| **400** | Parameter tidak sah / sekatan moderasi kandungan atau hak cipta |
| **402** | Baki akaun tidak mencukupi (**bukan** 429) |
| **429** | Had kadar RPS/RPM token, atau terlalu banyak tugas dalam penerbangan semasa baki rendah |
| **403** | Keizinan token/IP/model (untuk baki lihat 402; untuk sekatan kandungan lihat 400) |
| **200 + `status: failed`** | Kegagalan perniagaan bagi tugas panjang seperti video tak segerak (lazim semasa pengundian) |

Kod respons HTTP sepadan dengan `status_code` dalam log panggilan konsol dan boleh dijejak mengikut `log_id`.


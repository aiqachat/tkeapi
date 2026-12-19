# MiniMax 비디오 네이티브 API 안내

클라이언트가 이미 MiniMax 공식 비디오 요청 페이로드를 사용하고 있다면 Base URL을 본 플랫폼으로 변경하고 MiniMax의 네이티브 엔드포인트와 필드를 그대로 사용할 수 있습니다. [비디오 생성 API](https://platform.minimax.cn/docs/api-reference/video-generation-v2-create)

### 1. 비디오 작업 제출
* **경로**: `/v2/video_generation`
* **요청 메서드**: `POST`

공식 `content` 멀티모달 배열과 `resolution`, `ratio`, `duration`, `callback_url`, `aigc_watermark` 등 네이티브 필드를 지원합니다.

### 2. 작업 상태 조회
* **경로**: `/v2/query/video_generation/{task_id}`
* **요청 메서드**: `GET`

### 3. 호환성 안내
* OpenAI SDK를 사용하는 경우 계속 `/v1/video/generations`를 사용하세요.
* 이미 MiniMax 공식 SDK / 요청 본문을 연동한 경우 `/v2/video_generation`을 직접 사용하세요.
* 두 가지 진입점 모두 동일한 모델 권한, 채널 라우팅, 과금 및 로그 시스템을 공유합니다.
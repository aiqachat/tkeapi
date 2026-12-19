/** 文档树节点（与 DocsApi / Portal 公共字段对齐） */
export type DocsTreeNode = {
  id: number;
  slug?: string;
  custom_slug_enabled?: boolean;
  custom_slug?: string;
  is_dir: boolean;
  children?: DocsTreeNode[];
};

function findDocBySlug(nodes: DocsTreeNode[], slug: string): DocsTreeNode | null {
  for (const n of nodes) {
    if (!n.is_dir && n.slug === slug) return n;
    if (n.children?.length) {
      const found = findDocBySlug(n.children, slug);
      if (found) return found;
    }
  }
  return null;
}

function findParentSlug(nodes: DocsTreeNode[], targetId: number): string | null {
  for (const node of nodes) {
    if (node.children?.some((c) => c.id === targetId)) {
      return node.slug || null;
    }
    if (node.children?.length) {
      const found = findParentSlug(node.children, targetId);
      if (found) return found;
    }
  }
  return null;
}

const idToDocSlug = (docId: number) => `doc${String(docId).padStart(4, '0')}`;

const DOC_URL_LANG_CODES = [
  'zh',
  'zh-TW',
  'en',
  'ja',
  'ko',
  'vi',
  'th',
  'ms',
  'fr',
  'de',
  'es',
  'pt',
  'ru',
  'ar',
] as const;

/** 归一化文档独立 URL 中的语种前缀片段；非支持语种返回 null */
export function normalizeDocUrlLang(raw?: string | null): string | null {
  if (!raw) return null;
  const clean = raw.trim().replace(/_/g, '-');
  const lower = clean.toLowerCase();
  if (lower === 'zh-tw' || lower === 'zh-hk' || lower === 'zh-mo' || lower.startsWith('zh-hant')) {
    return 'zh-TW';
  }
  const primary = lower.split('-')[0] || '';
  for (const code of DOC_URL_LANG_CODES) {
    if (code.toLowerCase() === lower || code.toLowerCase() === primary) {
      return code;
    }
  }
  return null;
}

/** 解析文章页面 URL 末端片段：开启独立文章路由别名优先 -> 预设语义 slug -> 站点默认 docXXXX */
export function getDocLeafSlug(doc: {
  id: number;
  slug?: string;
  custom_slug_enabled?: boolean | number;
  custom_slug?: string;
}): string {
  const custom = doc.custom_slug?.trim();
  if (doc.custom_slug_enabled && custom) {
    return encodeURIComponent(custom);
  }
  const preset = doc.slug?.trim();
  if (preset) {
    return encodeURIComponent(preset);
  }
  return idToDocSlug(doc.id);
}

/** 构建错误码专页等内置 slug 文档的站内链接 */
export function buildDocHref(
  tree: DocsTreeNode[],
  articleSlug: string,
  basePath: string,
  opts?: { numericId?: boolean },
): string {
  const doc = findDocBySlug(tree, articleSlug);
  if (!doc) return '#';
  if (opts?.numericId) return `${basePath}/${doc.id}`;
  const parentSlug = findParentSlug(tree, doc.id);
  const leaf = getDocLeafSlug(doc);
  return parentSlug ? `${basePath}/${encodeURIComponent(parentSlug)}/${leaf}` : `${basePath}/${leaf}`;
}

export function applyDocsContentVars(
  content: string,
  vars: Record<string, string>,
  docHrefOpts?: { tree: DocsTreeNode[]; basePath: string; numericId?: boolean },
): string {
  let out = content;
  for (const [key, val] of Object.entries(vars)) {
    out = out.replaceAll(`{{${key}}}`, val);
  }
  if (docHrefOpts && out.includes('{{doc:')) {
    out = out.replace(/\{\{doc:([A-Za-z0-9_-]+)\}\}/g, (_m, slug: string) =>
      buildDocHref(docHrefOpts.tree, slug, docHrefOpts.basePath, {
        numericId: docHrefOpts.numericId,
      }),
    );
  }
  return out;
}

/** 14 语种全 Unicode 兼容标题锚点生成（与后端 Rust `slugify_heading` / `slugify_anchor` 严格对齐） */
export function slugifyDocHeading(text: string): string {
  const cleaned = text
    .toLowerCase()
    .replace(/[^\p{L}\p{N}\s_-]/gu, '')
    .trim()
    .replace(/\s+/g, '-');
  return cleaned || 'section';
}

/** 从渲染后 Markdown 提取首段纯净摘要（供 SPA 切页动态更新 `<meta name="description">`） */
export function extractPlainDocSummary(markdown: string, fallback: string): string {
  let inFence = false;
  for (const rawLine of markdown.split('\n')) {
    const line = rawLine.trim();
    if (line.startsWith('```') || line.startsWith('~~~')) {
      inFence = !inFence;
      continue;
    }
    if (
      inFence ||
      !line ||
      line.startsWith('#') ||
      line.startsWith(':::') ||
      line.startsWith('===') ||
      line.startsWith('|') ||
      line.startsWith('---') ||
      line.startsWith('> [!')
    ) {
      continue;
    }
    const cleaned = line
      .replace(/^[>*-\s]+/, '')
      .replace(/\[([^\]]+)\]\([^)]*\)/g, '$1')
      .replace(/[`*_~]/g, '')
      .replace(/\s+/g, ' ')
      .trim();
    if (cleaned.length >= 6) {
      return cleaned.length > 155 ? `${cleaned.slice(0, 155).trimEnd()}…` : cleaned;
    }
  }
  return fallback.length > 155 ? `${fallback.slice(0, 155).trimEnd()}…` : fallback;
}

const PRESET_DEFAULT_TITLES: Record<string, string[]> = {
  quickstart: ["快速开始","快速開始","Quick Start","Quickstart","クイックスタート","빠른 시작","Bắt đầu nhanh","เริ่มต้นอย่างรวดเร็ว","Mula Pantas","Démarrage rapide","Schnellstart","Inicio rápido","Início rápido","Быстрый старт","البدء السريع"],
  examples: ["常用调用示例","调用示例","呼叫範例","Common Usage Examples","Common Call Examples","Examples","よく使う呼び出し例","常用呼び出し例","コード例","자주 쓰는 호출 예제","공통 호출 예시","호출 예제","Ví dụ gọi phổ biến","Ví dụ","ตัวอย่างการเรียกใช้","Contoh","Exemples","Beispiele","Ejemplos","Exemplos","Примеры","أمثلة الاستخدام"],
  openai: ["OpenAI 兼容协议","OpenAI 协议","OpenAI 協議","OpenAI Compatible Protocol","OpenAI Compatible","OpenAI 互換プロトコル","OpenAI 互換","OpenAI 호환 프로토콜","OpenAI 호환","Giao thức tương thích OpenAI","Chuẩn OpenAI","รองรับ OpenAI","Serasi OpenAI","Compatible OpenAI","OpenAI-kompatibel","Compatible con OpenAI","Compatível com OpenAI","OpenAI-совместимый","متوافق مع OpenAI"],
  "volcengine-ark": ["火山引擎(方舟)原生协议","火山方舟","Volcengine (Ark) Native Protocol","Volcengine Ark Protocol","Volcengine Ark","Volcengine (Ark) ネイティブプロトコル","Volcengine Ark プロトコル","Volcengine (Ark) 네이티브 프로토콜","Volcengine Ark 프로토콜","Giao thức gốc Volcengine (Ark)","Giao thức Volcengine Ark"],
  "ali-kling": ["厂商原生协议(百炼/可灵/MiniMax/Vidu)","厂商原生接口","廠商原生介面","Vendor Native Protocols (DashScope/Kling/MiniMax/Vidu)","Native APIs","ベンダーネイティブプロトコル (DashScope/Kling/MiniMax/Vidu)","各社ネイティブプロトコル (DashScope/Kling/MiniMax/Vidu)","ネイティブ API","벤더 네이티브 프로토콜 (DashScope/Kling/MiniMax/Vidu)","공급업체 네이티브 프로토콜 (DashScope/Kling/MiniMax/Vidu)","네이티브 API","Giao thức gốc nhà cung cấp (DashScope/Kling/MiniMax/Vidu)","Giao thức gốc của nhà cung cấp (DashScope/Kling/MiniMax/Vidu)","API gốc hãng","API ดั้งเดิมของค่ายต่างๆ","API Asli","API natives","Native Hersteller-APIs","APIs nativas","Нативные API","واجهات API الأصلية"],
  "google-anthropic": ["Google与Anthropic协议","Google & Anthropic","Google & Anthropic Protocols","Google & Anthropic Protocol","Google & Anthropic プロトコル","Google & Anthropic 프로토콜","Giao thức Google & Anthropic","Google и Anthropic","Google و Anthropic"],
  errors: ["错误码排查","错误码","錯誤碼","Error Code Troubleshooting","Troubleshooting","Error Codes","エラーコードとトラブルシューティング","トラブルシューティング","エラーコード","오류 코드 및 문제 해결","문제 해결","오류 코드","Mã lỗi & Khắc phục sự cố","Khắc phục sự cố","Mã lỗi","รหัสข้อผิดพลาด","Kod Ralat","Codes d'erreur","Fehlercodes","Códigos de error","Códigos de erro","Коды ошибок","رموز الخطأ"],
  "site-api": ["站点功能API","平台 API","Site Management API","Site Functions API","Platform API","サイト管理 API","サイト機能 API","プラットフォーム API","사이트 기능 API","플랫폼 API","API chức năng trang","API chức năng trang web","API nền tảng","API ของแพลตฟอร์ม","API Platform","API Plateforme","Plattform-API","API de plataforma","API da plataforma","API платформы","واجهة API للمنصة"],
  "best-practices": ["最佳实践","最佳實踐","Best Practices","ベストプラクティス","모범 사례","베스트 프랙티스","Thực hành tốt nhất","แนวทางปฏิบัติที่ดีที่สุด","Amalan Terbaik","Bonnes pratiques","Buenas prácticas","Boas práticas","Лучшие практики","أفضل الممارسات"],
  "auth-guide": ["快速开始与鉴权说明","快速开始与鉴权","快速開始與鑑權","Quick Start & Authentication","Quickstart & Auth","クイックスタートと認証ガイド","クイックスタートと認証仕様","認証とクイックスタート","빠른 시작 및 인증 안내","빠른 시작 및 인증 설명","인증 및 빠른 시작","Hướng dẫn bắt đầu nhanh & Xác thực","Bắt đầu nhanh và Hướng dẫn xác thực","Xác thực & Bắt đầu","เริ่มต้นใช้งานและการยืนยันตัวตน","Mula Pantas & Pengesahan","Authentification","Authentifizierung","Autenticación","Autenticação","Аутентификация","المصادقة والبدء"],
  endpoints: ["开放端点一览表","接口端点","介面端點","Available Endpoints Overview","API Endpoints Overview","Endpoints","利用可能なエンドポイント一覧","公開エンドポイント一覧","エンドポイント","오픈 엔드포인트 목록","공개 엔드포인트 목록","엔드포인트","Tổng quan các Endpoint mở","Danh sách các điểm cuối mở","Điểm cuối (Endpoints)","รายการเอ็นด์พอยต์","Titik Akhir","Points de terminaison","Endpunkte","Puntos de enlace (Endpoints)","Endpoints Disponíveis","Эндпоинты","نقاط النهاية (Endpoints)"],
  "codex-claude-guide": ["Codex & Claude Code 接入指南","Codex与Claude Code接入指南","Codex与Claude Code","Codex 与 Claude Code","Codex 與 Claude Code","Codex & Claude Code Integration Guide","Codex & Claude Code","Codex & Claude Code 接続ガイド","Codex & Claude Code 連携ガイド","Codex & Claude Code 연동 가이드","Hướng dẫn tích hợp Codex & Claude Code","Codex與Claude Code","Codex и Claude Code","Codex و Claude Code"],
  "workbuddy-guide": ["WorkBuddy 接入指南","WorkBuddy Integration Guide","WorkBuddy 連携ガイド","WorkBuddy 연동 가이드","Hướng dẫn tích hợp WorkBuddy","คู่มือการเชื่อมต่อ WorkBuddy","Panduan Integrasi WorkBuddy","Guide d'intégration WorkBuddy","WorkBuddy-Integrationsleitfaden","Guía de integración de WorkBuddy","Guia de integração do WorkBuddy","Руководство по интеграции WorkBuddy","دليل تكامل WorkBuddy"],
  chat: ["聊天 Chat","聊天 Chat（OpenAI 兼容）","对话补全 (Chat)","對話補全 (Chat)","Chat Completions","Chat Completions (Chat)","Chat (OpenAI Compatible)","Chat (OpenAI)","チャット (OpenAI)","채팅 (OpenAI)","Trò chuyện (OpenAI)","แชท (OpenAI)","Sembang (OpenAI)","Чат (OpenAI)","المحادثة (OpenAI)"],
  "chat-anthropic": ["聊天 Anthropic","聊天 Anthropic（原生 Messages）","对话消息 (Anthropic)","對話訊息 (Anthropic)","Anthropic Messages","Chat Messages (Anthropic)","Chat Anthropic","Chat Anthropic (Native Messages)","Messages (Anthropic)","メッセージ (Anthropic)","메시지 (Anthropic)","Tin nhắn (Anthropic)","ข้อความสนทนา (Anthropic)","Mesej (Anthropic)","Mensajes (Anthropic)","Mensagens (Anthropic)","Сообщения (Anthropic)","الرسائل (Anthropic)"],
  "gpt-image": ["gpt-image 图像生成","GPT-Image 图像生成与编辑接入指南","GPT 图像生成","GPT 圖像生成","gpt-image Generation","GPT-Image Generation","GPT Image Generation","GPT-Image Generation and Editing Integration Guide","GPT Images","GPT 画像生成","GPT-Image 画像生成・編集 連携ガイド","GPT 이미지 생성","GPT-Image 이미지 생성 및 편집 연동 가이드","Tạo ảnh GPT","Hướng dẫn tích hợp Tạo và Chỉnh sửa hình ảnh GPT-Image","สร้างรูปภาพ GPT","Imej GPT","Images GPT","GPT-Bilder","Imágenes GPT","Imagens GPT","Изображения GPT","صور GPT"],
  "google-image": ["Google 图像生成","gemini-3.1 图像生成","谷歌 gemini-3.1 图像生成接入指南","Gemini 图像生成","Gemini 圖像生成","Google Image Generation","Google gemini-3.1 Generation","Google Gemini-3.1 Image Generation","Gemini Image Generation","Google Images","Google 画像生成","Google 이미지 생성","Tạo ảnh Google","สร้างรูปภาพ Google","Imej Google","Images Google","Google-Bilder","Imágenes Google","Imagens Google","Изображения Google","صور Google"],
  "volc-image": ["Seedream图像生成","Seedream圖像生成","seedream图像生成","seedream圖像生成","火山方舟 图像生成","doubao-seedream 图像生成","doubao-seedream 图像生成接入指南","Seedream 图像生成","火山方舟图像","火山方舟圖像","Volcengine Image Generation","Volcengine doubao-seedream Generation","doubao-seedream Image Generation Integration Guide","Seedream Image Generation","Volcengine Images","Seedream 画像生成","Seedream 이미지 생성","Tạo ảnh Seedream","สร้างรูปภาพ Seedream","Imej Seedream","Images Volcengine","Volcengine-Bilder","Imágenes Volcengine","Imagens Volcengine","Изображения Seedream","صور Seedream"],
  "volc-video": ["Seedance视频生成","Seedance影片生成","seedance视频生成","seedance影片生成","火山方舟 视频生成","火山引擎(方舟)视频生成接入指南","Seedance 视频生成","火山方舟视频","火山方舟影片","Volcengine Video Generation","Volcengine Seedance Video Generation","Seedance Video Generation","Volcengine Video","Seedance 動画生成","Seedance 비디오 생성","Tạo video Seedance","สร้างวิดีโอ Seedance","Video Seedance","Vidéo Volcengine","Volcengine-Video","Video Volcengine","Vídeo Volcengine","Видео Seedance","فيديو Seedance"],
  "volc-3d": ["火山方舟 3D 生成","Volcengine 3D Generation","Volcengine 3D 生成","Volcengine 3D 생성","Tạo 3D Volcengine","สร้าง 3D Volcengine","Penjanaan 3D Volcengine","3D Volcengine","Volcengine-3D","توليد 3D Volcengine"],
  "volc-audio": ["豆包语音与音频","豆包語音與音訊","Doubao Audio & TTS","Doubao 音声合成・オーディオ","Doubao 음성 합성 및 오디오","Âm thanh & TTS Doubao","เสียงและ TTS Doubao","Audio & TTS Doubao","Audio y TTS Doubao","Áudio e TTS Doubao","Аудио и TTS Doubao","الصوت و TTS Doubao"],
  "kling-image": ["Kling图像生成","Kling圖像生成","可灵 图像生成","Kling-v3 图像生成","可灵 Kling-v3 图像生成接入指南","可灵图像生成","可靈圖像生成","Kling Image Generation","Kling-v3 Image Generation","Kling-v3 Image Generation Example","Kling Images","Kling 画像生成","Kling 이미지 생성","Tạo ảnh Kling","สร้างรูปภาพ Kling","Imej Kling","Images Kling","Kling-Bilder","Imágenes Kling","Imagens Kling","Изображения Kling","صور Kling"],
  "mj-image": ["Midjourney图像生成","Midjourney 图像生成","Midjourney圖像生成","Midjourney 圖像生成","MJ 图像生成","MJ圖像生成","Midjourney Image Generation","Midjourney Images","MJ Image Generation","Midjourney 画像生成","Midjourney 이미지 생성","Tạo ảnh Midjourney","สร้างรูปภาพ Midjourney","Imej Midjourney","Images Midjourney","Midjourney-Bilder","Imágenes Midjourney","Imagens Midjourney","Изображения Midjourney","صور Midjourney"],
  "kling-video": ["Kling视频生成","Kling影片生成","可灵 视频生成","Kling-v3 视频生成","可灵 Kling 视频生成接入指南","可灵视频生成","可靈影片生成","Kling Video Generation","Kling-v3 Video Generation","Kling Video Generation Guide","Kling Video","Kling 動画生成","Kling 비디오 생성","Tạo video Kling","สร้างวิดีโอ Kling","Video Kling","Vidéo Kling","Kling-Video","Vídeo Kling","Видео Kling","فيديو Kling"],
  "wan-image": ["Qwen图片生成","Qwen圖片生成","阿里百炼 图像生成","千问 图像生成","通义万相图像","通義萬相圖像","DashScope Image Generation","Alibaba Qwen Image Generation","Qwen Image Generation","DashScope Images","Qwen 画像生成","Qwen 이미지 생성","Tạo ảnh Qwen","สร้างรูปภาพ Qwen","Imej Qwen","Images DashScope","DashScope-Bilder","Imágenes DashScope","Imagens DashScope","Изображения Qwen","صور Qwen"],
  "wan-video": ["WAN视频生成","WAN影片生成","阿里百炼 视频生成","万相 视频生成","通义万相视频","通義萬相影片","DashScope Video Generation","Alibaba Wan Video Generation","WAN Video Generation","DashScope Video","WAN 動画生成","WAN 비디오 생성","Tạo video WAN","สร้างวิดีโอ WAN","Video WAN","Vidéo DashScope","DashScope-Video","Video DashScope","Vídeo DashScope","Видео WAN","فيديو WAN"],
  "happywan-video": ["HappyWan视频生成","HappyWan影片生成","HappyWan 视频生成","HappyWan 影片生成","HappyWan Video Generation","HappyWan Video","HappyWan 動画生成","HappyWan 비디오 생성","Tạo video HappyWan","สร้างวิดีโอ HappyWan","Video HappyWan","Vidéo HappyWan","HappyWan-Video","Vídeo HappyWan","Видео HappyWan","فيديو HappyWan"],
  "qwen-audio": ["千问语音与音频","千問語音與音訊","Qwen Audio & TTS","Qwen 音声合成・オーディオ","Qwen 음성 합성 및 오디오","Âm thanh & TTS Qwen","เสียงและ TTS Qwen","Audio & TTS Qwen","Audio y TTS Qwen","Áudio e TTS Qwen","Аудио и TTS Qwen","الصوت و TTS Qwen"],
  "vidu-video": ["Vidu视频生成","Vidu影片生成","Vidu 视频生成","Vidu Q4 视频生成","Vidu Q4 视频生成接入指南","Vidu 影片生成","Vidu Video Generation","Vidu Q4 Video Generation","Vidu Q4 Video Generation Integration Guide","Vidu Video","Vidu 動画生成","Vidu 비디오 생성","Tạo video Vidu","สร้างวิดีโอ Vidu","Video Vidu","Vidéo Vidu","Vidu-Video","Vídeo Vidu","Видео Vidu","فيديو Vidu"],
  "minimax-video": ["MiniMax视频生成","MiniMax影片生成","MiniMax 视频生成","MiniMax 视频生成接入指南","MiniMax 影片生成","MiniMax Video Generation","MiniMax Video Generation Example","MiniMax Video","MiniMax 動画生成","MiniMax 비디오 생성","Tạo video MiniMax","สร้างวิดีโอ MiniMax","Video MiniMax","Vidéo MiniMax","MiniMax-Video","Vídeo MiniMax","Видео MiniMax","فيديو MiniMax"],
  "magi-video": ["MAGI-2视频生成","MAGI-2影片生成","MAGI-2 视频生成","MAGI-2 影片生成","MAGI-2 Video Generation","MAGI-2 Video","MAGI-2 動画生成","MAGI-2 비디오 생성","Tạo video MAGI-2","สร้างวิดีโอ MAGI-2","Video MAGI-2","Vidéo MAGI-2","MAGI-2-Video","Vídeo MAGI-2","Видео MAGI-2","فيديو MAGI-2"],
  "pixverse-video": ["PixVerse视频生成","PixVerse影片生成","PixVerse 视频生成","PixVerse 影片生成","PixVerse Video Generation","PixVerse Video","PixVerse 動画生成","PixVerse 비디오 생성","Tạo video PixVerse","สร้างวิดีโอ PixVerse","Video PixVerse","Vidéo PixVerse","PixVerse-Video","Vídeo PixVerse","Видео PixVerse","فيديو PixVerse"],
  "chat-completions": ["聊天与响应(Completions&Responses)","聊天与响应 (Completions & Responses)","对话与响应 (Chat)","對話與回應 (Chat)","Chat & Responses (Completions & Responses)","Chat & Responses","チャットと応答 (Completions & Responses)","チャットと応答","채팅 및 응답 (Completions & Responses)","채팅 및 응답","Trò chuyện & Phản hồi (Completions & Responses)","Trò chuyện và Phản hồi (Completions & Responses)","Chat & Phản hồi","แชทและการตอบกลับ","Sembang & Respons","Chat & Réponses","Chat & Antworten","Chat y Respuestas","Chat e Respostas","Чат и ответы","المحادثة والاستجابات"],
  images: ["图像生成与编辑(Images)","图像生成与编辑 (Images)","图像生成与编辑","圖像生成與編輯","Image Generation & Editing (Images)","Images","画像生成と編集 (Images)","画像生成・編集","이미지 생성 및 편집 (Images)","이미지 생성 및 편집","Tạo & Chỉnh sửa hình ảnh (Images)","Tạo và chỉnh sửa hình ảnh (Images)","Tạo & Sửa ảnh","รูปภาพ","Imej","Bilder","Imágenes","Imagens","Изображения","توليد الصور"],
  video: ["视频生成接口(Video)","视频生成接口 (Video)","视频生成 (Video)","影片生成 (Video)","Video Generation API (Video)","Video Generation (Video)","Video Generation","動画生成 API (Video)","ビデオ生成 (Video)","動画生成 (Video)","비디오 생성 API (Video)","비디오 생성 인터페이스 (Video)","비디오 생성","API tạo video (Video)","Giao diện tạo video (Video)","Tạo video","การสร้างวิดีโอ","Penjanaan Video","Génération vidéo","Videogenerierung","Generación de video","Geração de vídeo","Генерация видео","توليد الفيديو"],
  "3d": ["3D 生成 (3D)","3D Generation","3D 생성","Tạo mô hình 3D","การสร้าง 3D","Penjanaan 3D","Génération 3D","3D-Generierung","Generación 3D","Geração 3D","Генерация 3D","توليد ثلاثي الأبعاد (3D)"],
  "text-to-speech": ["语音合成(Text-to-Speech)","语音合成 (Text-to-Speech)","语音合成 (TTS)","語音合成 (TTS)","Text-to-Speech (TTS)","Audio & TTS","音声合成 (Text-to-Speech)","音声合成 (TTS)","음성 합성 (Text-to-Speech)","음성 합성 (TTS)","Chuyển văn bản thành giọng nói (Text-to-Speech)","Tổng hợp giọng nói (Text-to-Speech)","Giọng nói (TTS)","เสียงและ TTS","Audio & Sintesis Pertuturan (TTS)","Synthèse vocale (TTS)","Sprachsynthese (TTS)","Texto a voz (TTS)","Texto para fala (TTS)","Синтез речи (TTS)","تحويل النص إلى كلام (TTS)"],
  "balance-models": ["余额与可用模型查询(Info)","余额与可用模型查询 (Info)","余额与模型查询","餘額與模型查詢","Balance & Available Models Query (Info)","Quota & Available Models (Info)","Models & Balance","残高・利用可能モデル照会 (Info)","残高と利用可能なモデルの照会 (Info)","残高・モデル照会","잔액 및 사용 가능한 모델 조회 (Info)","잔액 및 모델 조회","Truy vấn số dư & Mô hình khả dụng (Info)","Tra cứu số dư và mô hình khả dụng (Info)","Số dư & Mô hình","โมเดลและยอดคงเหลือ","Model & Baki","Modèles & Solde","Modelle & Guthaben","Modelos y Saldo","Modelos e Saldo","Модели и баланс","النماذج والرصيد"],
  "volcengine-api": ["火山引擎(方舟)原生API接入","火山引擎 (方舟) 原生 API 接入","火山方舟原生接口","火山方舟原生介面","Volcengine (Ark) Native API Integration","Volcengine Ark Native API","Ark Native API","Volcengine (Ark) ネイティブ API 接続","Volcengine Ark ネイティブ API 接続","Ark ネイティブ API","Volcengine (Ark) 네이티브 API 연동","Volcengine Ark 기본 API 접속","Ark 네이티브 API","Tích hợp API gốc Volcengine (Ark)","Kết nối API gốc Volcengine Ark","API gốc Ark","API ดั้งเดิมของ Ark","API Asli Ark","API native Ark","Native Ark-API","API nativa de Ark","API nativa Ark","Нативный API Ark","واجهة Ark الأصلية"],
  "volcengine-mediakit": ["火山MediaKit媒体处理增强","火山 MediaKit 媒体处理增强","火山 MediaKit","Volcengine MediaKit Media Processing Enhancement","Volcengine MediaKit Enhancement","Volcengine MediaKit","Volcengine MediaKit メディア処理強化","Volcengine MediaKit メディア処理機能の强化","Volcengine MediaKit 미디어 처리 강화","Volcengine MediaKit 미디어 처리 향상","Tăng cường xử lý đa phương tiện Volcengine MediaKit","Tăng cường xử lý phương tiện Volcengine MediaKit"],
  "ali-dashscope": ["阿里百炼(DashScope)原生接入","阿里百炼 (DashScope) 原生接入","阿里百炼 (DashScope)","阿里百煉 (DashScope)","Alibaba Bailian (DashScope) Native Integration","Ali DashScope Native API","Alibaba DashScope","Alibaba Bailian (DashScope) ネイティブ接続","アリ百煉 (DashScope) ネイティブ接続","Alibaba Bailian (DashScope) 네이티브 연동","알리 백련 (DashScope) 기본 접속","Tích hợp gốc Alibaba Bailian (DashScope)","Kết nối gốc Ali DashScope"],
  "kling-ai": ["可灵AI(Kling)原生接入","可灵 AI (Kling) 原生接入","可灵 AI (Kling)","可靈 AI (Kling)","Kling AI Native Integration","Kling AI Native Protocol","Kling AI","Kling AI ネイティブ接続","可霊 AI (Kling) ネイティブプロトコル仕様","Kling AI 네이티브 연동","클링 AI (Kling) 기본 프로토콜 설명","Tích hợp gốc Kling AI","Giao thức gốc Kling AI"],
  "minimax-native": ["MiniMax 视频原生接入","MiniMax 原生接口","MiniMax 原生介面","MiniMax Video Native Integration","MiniMax Native Video API","MiniMax Native","MiniMax 動画ネイティブ接続","MiniMax ネイティブ","MiniMax 비디오 네이티브 연동","MiniMax 네이티브","Tích hợp gốc Video MiniMax","API ดั้งเดิมของ MiniMax","MiniMax Asli","API native MiniMax","Native MiniMax-API","MiniMax Nativo","Нативный API MiniMax","MiniMax الأصلي"],
  "vidu-native": ["Vidu 官方原生接入","Vidu 原生接口","Vidu 原生介面","Vidu Official Native Integration","Vidu Native Protocol Integration","Vidu Native","Vidu 公式ネイティブ接続","Vidu ネイティブ","Vidu 공식 네이티브 연동","Vidu 네이티브","Tích hợp gốc chính thức Vidu","API ดั้งเดิมของ Vidu","Vidu Asli","API native Vidu","Native Vidu-API","Vidu Nativo","Нативный API Vidu","Vidu الأصلي"],
  "magi-native": ["MAGI-2 原生接口","MAGI-2 原生介面","MAGI-2 官方原生接入","MAGI-2 Native","MAGI-2 Official Native Integration","MAGI-2 ネイティブ","MAGI-2 네이티브","API ดั้งเดิมของ MAGI-2","MAGI-2 Asli","API native MAGI-2","Native MAGI-2-API","MAGI-2 Nativo","Нативный API MAGI-2","MAGI-2 الأصلي"],
  "google-gemini": ["GoogleGemini原生接入","Google Gemini 原生接入","Google Gemini","Google Gemini Native Integration","Google Gemini Native API","Google Gemini ネイティブ接続","Google Gemini 네이티브 연동","Google Gemini 기본 접속","Tích hợp gốc Google Gemini","Kết nối gốc Google Gemini"],
  "anthropic-claude": ["AnthropicClaude原生接入","Anthropic Claude 原生接入","Anthropic Claude","Anthropic Claude Native Integration","Anthropic Claude Native API","Anthropic Claude ネイティブ接続","Anthropic Claude 네이티브 연동","Anthropic Claude 기본 접속","Tích hợp gốc Anthropic Claude","Kết nối gốc Anthropic Claude"],
  "error-codes": ["网关常见错误码与排查","网关错误码","閘道錯誤碼","Common Gateway Error Codes & Troubleshooting","Gateway Error Codes & Troubleshooting","Gateway Error Codes","ゲートウェイの一般的なエラーコードと対処法","ゲートウェイの一般的なエラーコードとトラブルシューティング","ゲートウェイエラー","게이트웨이 주요 오류 코드 및 해결 방법","게이트웨이 공통 오류 코드 및 문제 해결","게이트웨이 오류 코드","Mã lỗi cổng thường gặp & Cách khắc phục","Mã lỗi cổng thông tin phổ biến và khắc phục sự cố","Mã lỗi Gateway","รหัสข้อผิดพลาดของเกตเวย์","Kod Ralat Gerbang","Codes d'erreur passerelle","Gateway-Fehlercodes","Códigos de error del gateway","Códigos de erro do gateway","Коды ошибок шлюза","رموز خطأ البوابة"],
  "site-api-overview": ["站点API概述与认证方式","站点 API 概述与认证方式","概述与认证","概述與認證","Site API Overview & Authentication","Overview & Auth","サイト API の概要と認証方式","サイト API 概要と認証","概要と認証","사이트 API 개요 및 인증 방식","사이트 API 개요 및 인증","개요 및 인증","Tổng quan API trang & Phương thức xác thực","Tổng quan về API Trang web & Xác thực","Tổng quan & Xác thực","ภาพรวมและการยืนยันตัวตน","Gambaran Keseluruhan & Pengesahan","Aperçu & Auth","Übersicht & Auth","Resumen y Auth","Visão geral e Auth","Обзор и авторизация","نظرة عامة والمصادقة"],
  "site-api-user": ["令牌配额与信息","權杖配額與資訊","Token Quota & Info","トークン割り当てと情報","토큰 할당량 및 정보","Hạn mức & Thông tin Token","โควตาและข้อมูลโทเคน","Kuota & Maklumat Token","Quota et infos du Token","Token-Kontingent & Info","Cuota e info del Token","Cota e informações do Token","Квота и данные токена","حصة ومعلومات المفتاح","用户与钱包API","用户资料与钱包API","账户与钱包","帳戶與錢包","User Profile & Wallet API","User Profile & Wallet APIs","Account & Wallet","ユーザープロフィールとウォレット API","アカウントとウォレット","사용자 프로필 및 지갑 API","계정 및 지갑","API Hồ sơ người dùng & Ví","Hồ sơ Người dùng & API Ví","Tài khoản & Ví","บัญชีและกระเป๋าเงิน","Akaun & Dompet","Compte & Portefeuille","Konto & Wallet","Cuenta y Billetera","Conta e Carteira","Аккаунт и кошелёк","الحساب والمحفظة"],
  "site-api-tokens-logs": ["当前令牌日志","目前權杖日誌","Current Token Logs","現在のトークンログ","현재 토큰 로그","Nhật ký Token hiện tại","บันทึกของโทเคนปัจจุบัน","Log Token Semasa","Journaux du Token actuel","Protokolle des aktuellen Tokens","Registros del Token actual","Logs do Token atual","Логи текущего токена","سجلات المفتاح الحالي","令牌与使用日志API","API令牌与日志查询API","令牌与日志","權杖與日誌","API Tokens & Logs Query API","API Tokens & Usage Logs APIs","Tokens & Logs","API トークンとログ照会 API","API トークンと使用ログ API","トークンとログ","API 토큰 및 로그 조회 API","API 토큰 및 사용 로그 API","토큰 및 로그","API Truy vấn Token & Nhật ký","API Quản lý Token & Nhật ký Sử dụng","Token & Nhật ký","API Keys & Logs","API Keyとログ","API Key 및 로그","API Key & Nhật ký","API Keys และบันทึก","API Keys & Log","API Keys & Journaux","API Keys & Protokolle","API Keys y Registros","API Keys e Logs","API Keys и логи","API Keys والسجلات"],
  "site-api-models": ["模型列表查询","模型列表查詢","可用模型列表","Models List","Available Models List API","モデル一覧照会","利用可能モデル一覧","모델 목록 조회","Danh sách Mô hình","รายการโมเดล","Senarai Model","Liste des modèles","Modellliste abrufen","Lista de modelos","Lista de Modelos","Список моделей","استعلام قائمة النماذج"],
  "deploy-install": ["部署与安装指南","部署与安装","部署與安裝","Deployment & Installation Guide","Deployment","デプロイ＆インストールガイド","デプロイと導入","배포 및 설치 가이드","배포 및 설치","Hướng dẫn triển khai & cài đặt","Triển khai & Cài đặt","การติดตั้งและปรับใช้","Pemasangan & Atur Gerak","Déploiement","Bereitstellung","Despliegue","Implantação","Развёртывание","النشر والتثبيت"],
  "deploy-quickstart": ["一键快速部署指南","快速部署","Quick Deploy","クイックデプロイ","빠른 배포","Triển khai nhanh","ปรับใช้อย่างรวดเร็ว","Atur Gerak Pantas","Déploiement rapide","Schnell-Deployment","Despliegue rápido","Implantação rápida","Быстрое развёртывание","النشر السريع"],
  "deploy-maintenance": ["版本升级与日常运维备份指南","升级与运维","升級與運維","Upgrade & Ops","アップグレードと運用","업그레이드 및 운영","Nâng cấp & Vận hành","การอัปเกรดและดูแลรักษา","Naik Taraf & Operasi","Mise à niveau & Ops","Upgrade & Betrieb","Actualización y Ops","Atualização e Ops","Обновление и эксплуатация","الترقية والتشغيل"],
  "model-management-guide": ["模型管理与计费配置指南","模型与计费配置","模型與計費配置","Models & Billing","モデルと課金設定","모델 및 과금 설정","Mô hình & Tính phí","โมเดลและการคิดค่าบริการ","Model & Pengebilan","Modèles & Facturation","Modelle & Abrechnung","Modelos y Facturación","Modelos e Faturamento","Модели и тарификация","النماذج والفوترة"],
  "channel-management-guide": ["渠道管理与负载均衡配置指南","渠道与负载均衡","渠道與負載均衡","Channels & Load Balancing","チャネルと負荷分散","채널 및 로드밸런싱","Kênh & Cân bằng tải","ช่องทางและการกระจายโหลด","Saluran & Pengimbangan Beban","Canaux & Équilibrage","Kanäle & Load Balancing","Canales y Balanceo","Canais e Balanceamento","Каналы и балансировка","القنوات وتوازن الحمل"],
  business: ["商务合作","商務合作","Business Inquiry","ビジネス提携","비즈니스 제휴","Hợp tác kinh doanh","ติดต่อธุรกิจ","Pertanyaan Perniagaan","Partenariat","Geschäftspartnerschaft","Alianzas comerciales","Parcerias comerciais","Сотрудничество","الشراكة التجارية"],
  "system-advanced-api": ["系统高级接口","系統進階介面","System Advanced API","システム高度 API","시스템 고급 API","API Hệ thống Nâng cao","API ขั้นสูงของระบบ","API Lanjutan Sistem","API Avancée Système","Erweiterte System-API","API Avanzada del Sistema","API Avançada do Sistema","Расширенный API системы","واجهة برمجة التطبيقات المتقدمة للنظام"],
  "advanced-api-account": ["用户信息","用戶資訊","User Info","ユーザー情報","사용자 정보","Thông tin Người dùng","ข้อมูลผู้ใช้","Maklumat Pengguna","Infos utilisateur","Benutzerinfo","Información del usuario","Informações do usuário","Данные пользователя","معلومات المستخدم","账户与钱包","帳戶與錢包","Account & Wallet","账户信息","帳戶資訊","Account Info","アカウント情報","계정 정보","Thông tin Tài khoản","ข้อมูลบัญชี","Maklumat Akaun","Informations du compte","Kontoinformationen","Información de la cuenta","Informações da conta","Информация об аккаунте","معلومات الحساب"],
  "advanced-api-wallet": ["钱包信息","錢包資訊","Wallet Info","ウォレット情報","지갑 정보","Thông tin Ví","ข้อมูลกระเป๋าเงิน","Maklumat Dompet","Infos portefeuille","Wallet-Info","Información de billetera","Informações da carteira","Данные кошелька","معلومات المحفظة"],
  "advanced-api-tokens": ["令牌管理","權杖管理","Token Management","トークン管理","토큰 관리","Quản lý Token","การจัดการโทเคน","Pengurusan Token","Gestion des Tokens","Token-Verwaltung","Gestión de Tokens","Gestão de Tokens","Управление токенами","إدارة المفاتيح"],
  "advanced-api-logs": ["日志与任务","日誌與任務","Logs & Tasks","ログとタスク","로그 및 작업","Nhật ký & Tác vụ","บันทึกและงาน","Log & Tugasan","Journaux & Tâches","Protokolle & Aufgaben","Registros y Tareas","Logs e Tarefas","Логи и задачи","السجلات والمهام"],
  "advanced-api-models": ["模型与定价","模型與定價","Models & Pricing","モデルと料金","모델 및 요금","Mô hình & Giá","โมเดลและราคา","Model & Harga","Modèles et tarifs","Modelle & Preise","Modelos y precios","Modelos e preços","Модели и цены","النماذج والأسعار"],
};

const normalizeTitleForMatch = (s: string) =>
  s.replace(/^\d+[\s.\-_、]+/, '').replace(/\s+/g, '').toLowerCase();

export function formatPresetDocTitle(
  title: string,
  slug: string | undefined,
  docsT: (key: string, opts?: any) => string,
): string {
  if (!title) return '';
  const stripped = title.replace(/^\d+[\s.\-_、]+/, '').replace(/\s+/g, ' ').trim();
  if (slug && PRESET_DEFAULT_TITLES[slug]) {
    const norm = normalizeTitleForMatch(stripped);
    const isDefault = PRESET_DEFAULT_TITLES[slug].some(
      (candidate) => normalizeTitleForMatch(candidate) === norm,
    );
    if (isDefault) {
      const translated = docsT(`preset_slugs.${slug}`, { defaultValue: '' });
      if (translated && translated !== `preset_slugs.${slug}`) {
        return translated;
      }
    }
  }
  return stripped;
}

export function formatPresetCategoryName(
  name: string,
  docsT: (key: string, opts?: any) => string,
): string {
  if (!name) return '';
  const norm = name.replace(/\s+/g, '').toLowerCase();
  if (norm === 'api参考' || norm === 'api參考' || norm === 'apireference') {
    return docsT('preset_portal_categories.api_reference', { defaultValue: name.trim() });
  }
  if (norm === '使用指南' || norm === 'userguide' || norm === 'guides') {
    return docsT('preset_portal_categories.user_guide', { defaultValue: name.trim() });
  }
  if (norm === '商务合作' || norm === '商務合作' || norm === 'business') {
    return docsT('preset_portal_categories.business', { defaultValue: name.trim() });
  }
  return name.trim();
}

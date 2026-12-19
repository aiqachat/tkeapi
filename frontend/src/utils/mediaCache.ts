/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

const mediaAspectCache = new Map<string, string>();
const mediaDurationCache = new Map<string, string>();
const mediaDimensionCache = new Map<string, { width: number; height: number }>();
const mediaFileSizeCache = new Map<string, number>();

const META_STORAGE_KEY = 'pg2026_media_meta_cache_v1';
const MAX_META_ENTRIES = 600;
let metaPersistTimer: number | null = null;

function hydrateMediaMetaFromSession(): void {
  if (typeof window === 'undefined') return;
  try {
    const raw = sessionStorage.getItem(META_STORAGE_KEY);
    if (!raw) return;
    const parsed = JSON.parse(raw) as Record<
      string,
      { a?: string; d?: string; w?: number; h?: number; s?: number }
    >;
    if (!parsed || typeof parsed !== 'object') return;
    for (const [url, meta] of Object.entries(parsed)) {
      if (!url || !meta) continue;
      if (meta.a) mediaAspectCache.set(url, meta.a);
      if (meta.d) mediaDurationCache.set(url, meta.d);
      if (meta.w && meta.h && meta.w > 0 && meta.h > 0) {
        mediaDimensionCache.set(url, { width: meta.w, height: meta.h });
      }
      if (meta.s && meta.s > 0) {
        mediaFileSizeCache.set(url, meta.s);
      }
    }
  } catch {
    // ignore storage errors
  }
}

hydrateMediaMetaFromSession();

function schedulePersistMediaMeta(): void {
  if (typeof window === 'undefined' || metaPersistTimer !== null) return;
  metaPersistTimer = window.setTimeout(() => {
    metaPersistTimer = null;
    try {
      const urls = new Set<string>([
        ...mediaAspectCache.keys(),
        ...mediaDurationCache.keys(),
        ...mediaDimensionCache.keys(),
        ...mediaFileSizeCache.keys(),
      ]);
      const list = Array.from(urls).slice(-MAX_META_ENTRIES);
      const out: Record<string, { a?: string; d?: string; w?: number; h?: number; s?: number }> = {};
      for (const u of list) {
        const dim = mediaDimensionCache.get(u);
        out[u] = {
          a: mediaAspectCache.get(u),
          d: mediaDurationCache.get(u),
          w: dim?.width,
          h: dim?.height,
          s: mediaFileSizeCache.get(u),
        };
      }
      sessionStorage.setItem(META_STORAGE_KEY, JSON.stringify(out));
    } catch {
      // ignore quota errors
    }
  }, 400);
}

/** 获取素材 URL 已侦测到的真实自然宽高比 */
export function getCachedMediaAspect(url?: string): string | undefined {
  if (!url) return undefined;
  return mediaAspectCache.get(url);
}

/** 缓存素材 URL 已侦测到的真实自然宽高比（格式 "宽 / 高"） */
export function setCachedMediaAspect(url: string, ratio: string): void {
  if (url && ratio && /^\d+(\.\d+)?\s*\/\s*\d+(\.\d+)?$/.test(ratio)) {
    if (mediaAspectCache.get(url) !== ratio) {
      mediaAspectCache.set(url, ratio);
      schedulePersistMediaMeta();
    }
  }
}

/** 获取视频 URL 已侦测到的格式化时长 */
export function getCachedMediaDuration(url?: string): string | undefined {
  if (!url) return undefined;
  return mediaDurationCache.get(url);
}

/** 缓存视频 URL 已侦测到的格式化时长 */
export function setCachedMediaDuration(url: string, durationText: string): void {
  if (url && durationText) {
    if (mediaDurationCache.get(url) !== durationText) {
      mediaDurationCache.set(url, durationText);
      schedulePersistMediaMeta();
    }
  }
}

/** 获取素材 URL 已侦测到的真实像素尺寸 */
export function getCachedMediaDimensions(url?: string): { width: number; height: number } | undefined {
  if (!url) return undefined;
  return mediaDimensionCache.get(url);
}

/** 缓存素材 URL 已侦测到的真实像素尺寸 */
export function setCachedMediaDimensions(url: string, size: { width: number; height: number }): void {
  if (!url || !size || size.width <= 0 || size.height <= 0) return;
  const prev = mediaDimensionCache.get(url);
  if (!prev || prev.width !== size.width || prev.height !== size.height) {
    mediaDimensionCache.set(url, { width: size.width, height: size.height });
    if (!mediaAspectCache.has(url)) {
      mediaAspectCache.set(url, `${size.width} / ${size.height}`);
    }
    schedulePersistMediaMeta();
  }
}

/** 获取素材 URL 已侦测到的真实字节大小 */
export function getCachedMediaFileSize(url?: string): number | undefined {
  if (!url) return undefined;
  return mediaFileSizeCache.get(url);
}

/** 缓存素材 URL 已侦测到的真实字节大小 */
export function setCachedMediaFileSize(url: string, bytes: number): void {
  if (!url || !Number.isFinite(bytes) || bytes <= 0) return;
  if (mediaFileSizeCache.get(url) !== bytes) {
    mediaFileSizeCache.set(url, bytes);
    schedulePersistMediaMeta();
  }
}

/**
 * 本地视频二进制双层缓存：
 * 1. L1 内存 ObjectURL 池（LRU，单页切子路由或重复打开详情弹窗 0ms 同步命中，彻底消除 <video> 重建后的 206 Range 重拉流）
 * 2. L2 浏览器本地磁盘 CacheStorage（跨软刷新持久化，命中后直接从本地磁盘转内存 blob: URL，免公网重复下载）
 */
const VIDEO_CACHE_STORAGE_NAME = 'pg2026-video-blob-cache-v1';
const MAX_VIDEO_BLOB_ENTRIES = 48;
const MAX_VIDEO_BLOB_POOL_BYTES = 360 * 1024 * 1024; // 360 MB
const MAX_SINGLE_VIDEO_BYTES = 100 * 1024 * 1024; // 100 MB

const videoBlobUrlCache = new Map<string, { blobUrl: string; blob: Blob; size: number }>();
let totalVideoBlobBytes = 0;
const videoBlobInflight = new Map<string, Promise<string | null>>();
const videoBlobFailedUrls = new Set<string>();
const videoBlobProgress = new Map<string, number>();
const videoBlobProgressListeners = new Map<string, Set<(progress: number) => void>>();

function notifyVideoBlobProgress(url: string, progress: number): void {
  const clamped = Math.max(0, Math.min(1, progress));
  videoBlobProgress.set(url, clamped);
  const listeners = videoBlobProgressListeners.get(url);
  if (!listeners) return;
  for (const listener of listeners) {
    try {
      listener(clamped);
    } catch {
      // ignore listener errors
    }
  }
}

/** 订阅视频本地缓存加载进度（0~1），用于同步播放器进度条缓冲效果 */
export function subscribeVideoBlobProgress(
  url: string | undefined,
  listener: (progress: number) => void,
): () => void {
  if (!url) return () => {};
  if (url.startsWith('blob:') || url.startsWith('data:') || peekCachedVideoBlobUrl(url)) {
    listener(1);
    return () => {};
  }
  const existing = videoBlobProgress.get(url);
  if (existing !== undefined) {
    listener(existing);
  }
  let listeners = videoBlobProgressListeners.get(url);
  if (!listeners) {
    listeners = new Set();
    videoBlobProgressListeners.set(url, listeners);
  }
  listeners.add(listener);
  return () => {
    const current = videoBlobProgressListeners.get(url);
    if (!current) return;
    current.delete(listener);
    if (current.size === 0) {
      videoBlobProgressListeners.delete(url);
    }
  };
}

function putVideoBlobInMemory(url: string, blob: Blob): string {
  const existing = videoBlobUrlCache.get(url);
  if (existing) {
    videoBlobUrlCache.delete(url);
    videoBlobUrlCache.set(url, existing);
    notifyVideoBlobProgress(url, 1);
    return existing.blobUrl;
  }
  const size = blob.size || 0;
  if (size > 0) {
    setCachedMediaFileSize(url, size);
  }
  while (
    videoBlobUrlCache.size >= MAX_VIDEO_BLOB_ENTRIES ||
    (totalVideoBlobBytes + size > MAX_VIDEO_BLOB_POOL_BYTES && videoBlobUrlCache.size > 0)
  ) {
    const oldestKey = videoBlobUrlCache.keys().next().value;
    if (!oldestKey) break;
    const oldest = videoBlobUrlCache.get(oldestKey);
    videoBlobUrlCache.delete(oldestKey);
    videoBlobProgress.delete(oldestKey);
    if (oldest) {
      totalVideoBlobBytes = Math.max(0, totalVideoBlobBytes - oldest.size);
    }
  }
  const blobUrl = URL.createObjectURL(blob);
  videoBlobUrlCache.set(url, { blobUrl, blob, size });
  totalVideoBlobBytes += size;
  notifyVideoBlobProgress(url, 1);
  return blobUrl;
}

/** 同步读取内存已缓存的视频本地 blob: URL（切换子页面或再次打开预览时 0ms 秒开） */
export function peekCachedVideoBlobUrl(url?: string): string | undefined {
  if (!url) return undefined;
  if (url.startsWith('blob:') || url.startsWith('data:')) return url;
  const hit = videoBlobUrlCache.get(url);
  if (!hit) return undefined;
  videoBlobUrlCache.delete(url);
  videoBlobUrlCache.set(url, hit);
  return hit.blobUrl;
}

/** 同步读取内存已缓存的媒体二进制 Blob（点击下载时 0ms 直取免二次网络请求） */
export function peekCachedMediaBlob(url?: string): Blob | undefined {
  if (!url) return undefined;
  const hit = videoBlobUrlCache.get(url);
  if (!hit) return undefined;
  videoBlobUrlCache.delete(url);
  videoBlobUrlCache.set(url, hit);
  return hit.blob;
}

/** 异步从内存或浏览器本地 CacheStorage 读取已缓存的媒体 Blob */
export async function readCachedMediaBlob(url?: string): Promise<Blob | null> {
  if (!url) return null;
  const mem = peekCachedMediaBlob(url);
  if (mem && mem.size > 0) return mem;
  if (url.startsWith('blob:') || url.startsWith('data:')) return null;
  try {
    const hasCacheApi = typeof window !== 'undefined' && 'caches' in window;
    if (!hasCacheApi) return null;
    const cache = await window.caches.open(VIDEO_CACHE_STORAGE_NAME).catch(() => null);
    if (!cache) return null;
    const cachedRes = await cache.match(url).catch(() => undefined);
    if (cachedRes && cachedRes.ok) {
      const blob = await cachedRes.blob();
      if (blob.size > 0 && blob.size <= MAX_SINGLE_VIDEO_BYTES) {
        putVideoBlobInMemory(url, blob);
        return blob;
      }
    }
  } catch {
    // ignore cache storage errors
  }
  return null;
}

/** 将已下载的媒体 Blob 写入内存与浏览器本地 CacheStorage 缓存池 */
export function putCachedMediaBlob(url: string, blob: Blob): string {
  if (!url || !blob || blob.size <= 0) return '';
  if (url.startsWith('blob:') || url.startsWith('data:')) return url;
  videoBlobFailedUrls.delete(url);
  const blobUrl = putVideoBlobInMemory(url, blob);
  if (blob.size <= MAX_SINGLE_VIDEO_BYTES && typeof window !== 'undefined' && 'caches' in window) {
    void window.caches
      .open(VIDEO_CACHE_STORAGE_NAME)
      .then((cache) => {
        const headers = new Headers();
        if (blob.type) headers.set('content-type', blob.type);
        headers.set('content-length', String(blob.size));
        return cache.put(url, new Response(blob, { status: 200, headers }));
      })
      .catch(() => {});
  }
  return blobUrl;
}

/** 异步预热或从 CacheStorage 恢复视频本地 blob: URL */
export function warmVideoBlobCache(url?: string): Promise<string | null> {
  if (!url) return Promise.resolve(null);
  if (url.startsWith('blob:') || url.startsWith('data:')) return Promise.resolve(url);
  const memHit = peekCachedVideoBlobUrl(url);
  if (memHit) return Promise.resolve(memHit);
  if (videoBlobFailedUrls.has(url)) return Promise.resolve(null);
  const inflight = videoBlobInflight.get(url);
  if (inflight) return inflight;

  const task = (async (): Promise<string | null> => {
    try {
      const hasCacheApi = typeof window !== 'undefined' && 'caches' in window;
      const cache = hasCacheApi
        ? await window.caches.open(VIDEO_CACHE_STORAGE_NAME).catch(() => null)
        : null;

      if (cache) {
        const cachedRes = await cache.match(url).catch(() => undefined);
        if (cachedRes && cachedRes.ok) {
          const blob = await cachedRes.blob();
          if (blob.size > 0 && blob.size <= MAX_SINGLE_VIDEO_BYTES) {
            return putVideoBlobInMemory(url, blob);
          }
        }
      }

      const res = await fetch(url, {
        mode: 'cors',
        credentials: url.startsWith('/') ? 'same-origin' : 'omit',
      });
      if (!res.ok) {
        videoBlobFailedUrls.add(url);
        return null;
      }
      const ct = (res.headers.get('content-type') || '').toLowerCase();
      if (ct.includes('text/html')) {
        videoBlobFailedUrls.add(url);
        return null;
      }
      const cl = Number(res.headers.get('content-length') || 0);
      if (cl > MAX_SINGLE_VIDEO_BYTES) {
        videoBlobProgress.delete(url);
        return null;
      }

      let blob: Blob;
      if (res.body && typeof res.body.getReader === 'function' && cl > 0) {
        const reader = res.body.getReader();
        const chunks: BlobPart[] = [];
        let loadedBytes = 0;
        let lastNotified = 0;
        while (true) {
          const { done, value } = await reader.read();
          if (done) break;
          if (value && value.byteLength > 0) {
            loadedBytes += value.byteLength;
            if (loadedBytes > MAX_SINGLE_VIDEO_BYTES) {
              void reader.cancel().catch(() => {});
              videoBlobProgress.delete(url);
              return null;
            }
            chunks.push(value);
            const ratio = Math.min(0.99, loadedBytes / cl);
            if (ratio - lastNotified >= 0.015 || loadedBytes >= cl) {
              lastNotified = ratio;
              notifyVideoBlobProgress(url, ratio);
            }
          }
        }
        blob = new Blob(chunks, { type: res.headers.get('content-type') || undefined });
      } else {
        blob = await res.blob();
      }

      if (blob.size <= 0 || blob.size > MAX_SINGLE_VIDEO_BYTES) {
        videoBlobProgress.delete(url);
        return null;
      }
      if (cache) {
        const headers = new Headers();
        if (blob.type) headers.set('content-type', blob.type);
        headers.set('content-length', String(blob.size));
        void cache.put(url, new Response(blob, { status: 200, headers })).catch(() => {});
      }
      return putVideoBlobInMemory(url, blob);
    } catch {
      videoBlobProgress.delete(url);
      // 跨域资源在未开放 CORS 头时 fetch 会抛出 TypeError，仅对同源真正失败的请求记录拉黑，避免误拉黑有效第三方存储
      try {
        const parsed = new URL(url, window.location.href);
        if (parsed.origin === window.location.origin) {
          videoBlobFailedUrls.add(url);
        }
      } catch {
        videoBlobFailedUrls.add(url);
      }
      return null;
    } finally {
      videoBlobInflight.delete(url);
    }
  })();

  videoBlobInflight.set(url, task);
  return task;
}

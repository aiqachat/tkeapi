/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

/**
 * 同源下载中转 HMAC 短时效签名封装：
 * - 先从内存缓存获取 `{ exp, sig }`（距过期不足 60 秒视为临期自动重签）；
 * - 缺失或临期时调用 `POST /playground/download-sign`（或 `/playground-2026/download-sign`）；
 * - 携带 `exp` 与 `sig` 请求 `GET .../download-file`；
 * - 若遇 403（跨越 30 分钟边界、切换账号/团队视角或服务端切密钥），自动清缓存重签并重试 1 次。
 */
import request from './request';

export type DownloadSignSourceType =
  | 'log'
  | 'pg_asset'
  | 'pg26_asset'
  | 'pg26_workflow'
  | 'pg26_conv';

export type DownloadProxyPath =
  | '/playground/download-file'
  | '/playground-2026/download-file';

export interface SignedDownloadProgressEvent {
  loaded: number;
  total?: number;
}

export interface SignedDownloadOptions {
  proxyPath: DownloadProxyPath;
  url: string;
  filename?: string;
  timeout?: number;
  onDownloadProgress?: (evt: SignedDownloadProgressEvent) => void;
  sourceType?: DownloadSignSourceType;
  sourceId?: string | number | null;
}

interface SignPayload {
  url: string;
  exp: number;
  sig: string;
}

const EXPIRY_BUFFER_SECS = 60;
const MAX_SIG_CACHE_ENTRIES = 500;

const sigCache = new Map<string, SignPayload>();
const inflightSigns = new Map<string, Promise<SignPayload>>();

function resolveSignPath(proxyPath: DownloadProxyPath): string {
  return proxyPath === '/playground-2026/download-file'
    ? '/playground-2026/download-sign'
    : '/playground/download-sign';
}

function normalizeTargetUrl(rawUrl: string): string {
  const trimmed = (rawUrl || '').trim();
  if (!trimmed) return '';
  if (trimmed.startsWith('http://') || trimmed.startsWith('https://')) {
    return trimmed;
  }
  try {
    return new URL(trimmed, window.location.href).href;
  } catch {
    return trimmed;
  }
}

function cacheKeyOf(signPath: string, targetUrl: string): string {
  return `${signPath}\0${targetUrl}`;
}

function getFreshCachedSign(key: string): SignPayload | null {
  const cached = sigCache.get(key);
  if (!cached) return null;
  const nowSecs = Math.floor(Date.now() / 1000);
  if (cached.exp - EXPIRY_BUFFER_SECS <= nowSecs) {
    sigCache.delete(key);
    return null;
  }
  return cached;
}

function putCachedSign(key: string, value: SignPayload): void {
  if (sigCache.size >= MAX_SIG_CACHE_ENTRIES && !sigCache.has(key)) {
    const oldestKey = sigCache.keys().next().value;
    if (oldestKey !== undefined) {
      sigCache.delete(oldestKey);
    }
  }
  sigCache.set(key, value);
}

async function fetchDownloadSignature(
  signPath: string,
  targetUrl: string,
  sourceType?: DownloadSignSourceType,
  sourceId?: string | number | null,
  forceRefresh = false,
): Promise<SignPayload> {
  const key = cacheKeyOf(signPath, targetUrl);
  if (!forceRefresh) {
    const cached = getFreshCachedSign(key);
    if (cached) return cached;
    const inflight = inflightSigns.get(key);
    if (inflight) return inflight;
  }

  const body: Record<string, string> = { url: targetUrl };
  if (sourceType) body.source_type = sourceType;
  if (sourceId !== undefined && sourceId !== null && String(sourceId).trim() !== '') {
    body.source_id = String(sourceId).trim();
  }

  const task = (async (): Promise<SignPayload> => {
    const res = (await request.post(signPath, body, {
      timeout: 15000,
      ...({ skipErrorHandler: true } as any),
    })) as Partial<SignPayload> | undefined;

    if (!res || typeof res.exp !== 'number' || typeof res.sig !== 'string' || !res.sig) {
      throw new Error('获取下载签名失败');
    }
    const signed: SignPayload = {
      url: typeof res.url === 'string' && res.url ? res.url : targetUrl,
      exp: res.exp,
      sig: res.sig,
    };
    putCachedSign(key, signed);
    return signed;
  })();

  if (!forceRefresh) {
    inflightSigns.set(key, task);
  }
  try {
    return await task;
  } finally {
    if (inflightSigns.get(key) === task) {
      inflightSigns.delete(key);
    }
  }
}

async function extractErrorMessage(err: any, fallback: string): Promise<string> {
  const errData = err?.response?.data;
  if (errData instanceof Blob) {
    try {
      const text = await errData.text();
      const j = JSON.parse(text);
      return j?.error?.message || j?.message || fallback;
    } catch {
      return err?.message || fallback;
    }
  }
  if (errData && typeof errData === 'object') {
    return errData?.error?.message || errData?.message || err?.message || fallback;
  }
  return err?.message || fallback;
}

/**
 * 通过带 HMAC 签名的同源中转接口拉取文件 Blob（含内存缓存与 403 自动重签重试 1 次）。
 */
export async function requestSignedDownloadBlob(
  options: SignedDownloadOptions,
): Promise<Blob> {
  const {
    proxyPath,
    url,
    filename,
    timeout = 300000,
    onDownloadProgress,
    sourceType,
    sourceId,
  } = options;

  const targetUrl = normalizeTargetUrl(url);
  if (!targetUrl) {
    throw new Error('下载地址为空');
  }

  const signPath = resolveSignPath(proxyPath);
  const key = cacheKeyOf(signPath, targetUrl);

  const performDownload = async (forceRefresh: boolean): Promise<Blob> => {
    const signed = await fetchDownloadSignature(
      signPath,
      targetUrl,
      sourceType,
      sourceId,
      forceRefresh,
    );
    const params: Record<string, string | number> = {
      url: signed.url,
      exp: signed.exp,
      sig: signed.sig,
    };
    if (filename) {
      params.filename = filename;
    }
    const data = await request.get(proxyPath, {
      params,
      responseType: 'blob',
      timeout,
      onDownloadProgress,
      ...({ skipErrorHandler: true } as any),
    });
    if (!(data instanceof Blob)) {
      throw new Error('中转返回非文件');
    }
    if (data.type && data.type.includes('application/json')) {
      const text = await data.text();
      let msg = '下载中转失败';
      try {
        const j = JSON.parse(text);
        msg = j?.error?.message || j?.message || msg;
      } catch {
        /* ignore */
      }
      throw new Error(msg);
    }
    if (!data.size) {
      throw new Error('空文件');
    }
    return data;
  };

  try {
    return await performDownload(false);
  } catch (err: any) {
    if (err?.response?.status === 403) {
      sigCache.delete(key);
      try {
        return await performDownload(true);
      } catch (retryErr: any) {
        throw new Error(await extractErrorMessage(retryErr, '下载中转失败'));
      }
    }
    throw new Error(await extractErrorMessage(err, '下载中转失败'));
  }
}

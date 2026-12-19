/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useEffect, useLayoutEffect, useRef, useState } from 'react';
import type Artplayer from 'artplayer';
import type { Option } from 'artplayer';
import './ArtPlayerPreview.css';

type ArtPlayerPreviewProps = {
  url: string;
  className?: string;
  autoplay?: boolean;
  muted?: boolean;
  theme?: string;
  locale?: string;
  onReady?: () => void;
  onError?: () => void;
  onLoadedMetadata?: (info: { width: number; height: number; duration?: number }) => void;
  initialWidth?: number;
  initialHeight?: number;
  /** 外部（如本地 Blob 缓存预热）已下载到本地的进度 0~1，与 <video>.buffered 取最大值同步到进度条 */
  loadProgress?: number | null;
};

type LoadVisualState = 'idle' | 'indeterminate' | 'loading' | 'complete';

function artLang(locale?: string): NonNullable<Option['lang']> {
  const l = (locale || '').toLowerCase();
  if (l.startsWith('zh')) {
    return l.includes('tw') || l.includes('hk') || l.includes('hant') ? 'zh-tw' : 'zh-cn';
  }
  return 'en';
}

/** 默认按视频像素展示；超出可用区域才等比缩小，不放大。 */
function fitContain(
  videoW: number,
  videoH: number,
  maxW: number,
  maxH: number,
): { width: number; height: number } | null {
  if (videoW <= 0 || videoH <= 0 || maxW <= 0 || maxH <= 0) return null;
  const scale = Math.min(1, maxW / videoW, maxH / videoH);
  return {
    width: Math.max(1, Math.round(videoW * scale)),
    height: Math.max(1, Math.round(videoH * scale)),
  };
}

/** 视频元信息就绪前的默认占位盒：按 16:9 等比铺入可用区，避免首帧被父容器拉满成大黑框。 */
function fitAspect(
  aspectW: number,
  aspectH: number,
  maxW: number,
  maxH: number,
): { width: number; height: number } | null {
  if (aspectW <= 0 || aspectH <= 0 || maxW <= 0 || maxH <= 0) return null;
  const scale = Math.min(maxW / aspectW, maxH / aspectH);
  return {
    width: Math.max(1, Math.round(aspectW * scale)),
    height: Math.max(1, Math.round(aspectH * scale)),
  };
}

function getParentContentSize(parent: HTMLElement): { width: number; height: number } {
  const cs = window.getComputedStyle(parent);
  const padX = (parseFloat(cs.paddingLeft) || 0) + (parseFloat(cs.paddingRight) || 0);
  const padY = (parseFloat(cs.paddingTop) || 0) + (parseFloat(cs.paddingBottom) || 0);
  return {
    width: Math.max(0, parent.clientWidth - padX),
    height: Math.max(0, parent.clientHeight - padY),
  };
}

function getVideoBufferedRatio(video: HTMLVideoElement | null | undefined, url: string): number {
  if (url.startsWith('blob:') || url.startsWith('data:')) return 1;
  if (!video) return 0;
  const duration = video.duration;
  if (!Number.isFinite(duration) || duration <= 0) return 0;
  const { buffered, currentTime } = video;
  if (!buffered || buffered.length === 0) return 0;
  let end = 0;
  for (let i = 0; i < buffered.length; i++) {
    const start = buffered.start(i);
    const rangeEnd = buffered.end(i);
    if (currentTime >= start - 0.5 && currentTime <= rangeEnd + 0.5) {
      end = Math.max(end, rangeEnd);
    }
  }
  if (end <= 0) {
    end = buffered.end(buffered.length - 1);
  }
  return Math.max(0, Math.min(1, end / duration));
}

/** 视频已解出首帧数据但宽高为 0（常见于 Chrome 加载 ProRes/透明通道 MOV 时跳过不可解码视频轨、仅剩音轨或黑屏） */
function isUndecodableVideoTrack(video: HTMLVideoElement | null | undefined): boolean {
  return Boolean(
    video &&
      video.readyState >= HTMLMediaElement.HAVE_CURRENT_DATA &&
      (video.videoWidth === 0 || video.videoHeight === 0),
  );
}

let cachedArtplayerCtor: typeof Artplayer | null = null;
let artplayerLoadPromise: Promise<typeof Artplayer> | null = null;
const videoSizeByUrl = new Map<string, { width: number; height: number }>();

function loadArtplayerCtor(): Promise<typeof Artplayer> {
  if (cachedArtplayerCtor) return Promise.resolve(cachedArtplayerCtor);
  if (!artplayerLoadPromise) {
    artplayerLoadPromise = import('artplayer').then((m) => {
      cachedArtplayerCtor = m.default;
      return m.default;
    });
  }
  return artplayerLoadPromise;
}

const ArtPlayerPreview: React.FC<ArtPlayerPreviewProps> = ({
  url,
  className,
  autoplay = true,
  muted = true,
  theme = '#e4e4e7',
  locale,
  onReady,
  onError,
  onLoadedMetadata,
  initialWidth,
  initialHeight,
  loadProgress,
}) => {
  const shellRef = useRef<HTMLDivElement>(null);
  const containerRef = useRef<HTMLDivElement>(null);
  const artRef = useRef<Artplayer | null>(null);
  const urlRef = useRef(url);
  urlRef.current = url;
  const loadProgressRef = useRef(loadProgress);
  loadProgressRef.current = loadProgress;
  const hasErrorRef = useRef(false);
  const resolveKnownSize = () =>
    (url ? videoSizeByUrl.get(url) : undefined) ??
    (initialWidth && initialWidth > 0 && initialHeight && initialHeight > 0
      ? { width: initialWidth, height: initialHeight }
      : null);
  const videoSizeRef = useRef<{ width: number; height: number } | null>(resolveKnownSize());
  const applyFitRef = useRef<() => void>(() => {});
  const syncLoadedBarRef = useRef<(player?: Artplayer | null) => void>(() => {});
  const callbacksRef = useRef({ onReady, onError, onLoadedMetadata });
  callbacksRef.current = { onReady, onError, onLoadedMetadata };
  const [box, setBox] = useState<{ width: number; height: number } | null>(null);
  const [loadVisualState, setLoadVisualState] = useState<LoadVisualState>('idle');
  const [fallbackNative, setFallbackNative] = useState(false);

  syncLoadedBarRef.current = (targetPlayer?: Artplayer | null) => {
    const player = targetPlayer ?? artRef.current;
    const video = player?.video;
    const activeUrl = urlRef.current;
    const rawExternal = loadProgressRef.current;
    const externalLoaded =
      typeof rawExternal === 'number' && Number.isFinite(rawExternal)
        ? Math.max(0, Math.min(1, rawExternal))
        : null;
    const bufferedRatio = getVideoBufferedRatio(video, activeUrl);
    const rawCombined = Math.max(bufferedRatio, externalLoaded ?? 0);
    const effectiveLoaded = rawCombined >= 0.995 ? 1 : rawCombined;

    if (player) {
      player.emit('setBar', 'loaded', effectiveLoaded);
    }

    let nextState: LoadVisualState = 'idle';
    if (effectiveLoaded >= 1) {
      nextState = 'complete';
    } else if (hasErrorRef.current) {
      nextState = 'idle';
    } else if (effectiveLoaded > 0) {
      const activeExternal = externalLoaded !== null && externalLoaded > 0 && externalLoaded < 1;
      const activeVideoNet = Boolean(video && video.networkState === HTMLMediaElement.NETWORK_LOADING);
      nextState = activeExternal || activeVideoNet ? 'loading' : 'idle';
    } else if (!video || video.networkState === HTMLMediaElement.NETWORK_LOADING || video.readyState < 2 || externalLoaded === 0) {
      nextState = 'indeterminate';
    }
    setLoadVisualState((prev) => (prev === nextState ? prev : nextState));
  };

  applyFitRef.current = () => {
    const parent = shellRef.current?.parentElement;
    if (!parent) return;
    const { width: availW, height: availH } = getParentContentSize(parent);
    const vs = videoSizeRef.current;
    const next = vs
      ? fitContain(vs.width, vs.height, availW, availH)
      : fitAspect(16, 9, availW, availH);
    if (!next) return;
    setBox((prev) =>
      prev && prev.width === next.width && prev.height === next.height ? prev : next,
    );
  };

  useLayoutEffect(() => {
    videoSizeRef.current = resolveKnownSize();
    applyFitRef.current();
  }, [url, initialWidth, initialHeight]);

  useEffect(() => {
    const parent = shellRef.current?.parentElement;
    if (!parent) return;
    const ro = new ResizeObserver(() => applyFitRef.current());
    ro.observe(parent);
    return () => ro.disconnect();
  }, []);

  useEffect(() => {
    const art = artRef.current;
    if (!art || !box) return;
    art.emit('resize');
  }, [box]);

  useEffect(() => {
    syncLoadedBarRef.current();
  }, [loadProgress, url]);

  useEffect(() => {
    const el = containerRef.current;
    if (!el || !url) return;

    let cancelled = false;
    let art: Artplayer | null = null;
    hasErrorRef.current = false;

    const reportSize = (player: Artplayer) => {
      const v = player.video;
      if (!v?.videoWidth || !v.videoHeight) return;
      const size = { width: v.videoWidth, height: v.videoHeight };
      videoSizeByUrl.set(url, size);
      videoSizeRef.current = size;
      applyFitRef.current();
      const duration = Number.isFinite(v.duration) ? v.duration : undefined;
      callbacksRef.current.onLoadedMetadata?.({ ...size, duration });
    };

    const mountPlayer = (ArtplayerCtor: typeof Artplayer) => {
      if (cancelled || !containerRef.current) return;

      ArtplayerCtor.CONTEXTMENU = false;
      ArtplayerCtor.NOTICE_TIME = 0;

      const player = new ArtplayerCtor({
        container: containerRef.current,
        url,
        theme,
        lang: artLang(locale),
        volume: 0.7,
        autoplay,
        muted,
        autoSize: false,
        autoMini: false,
        playbackRate: true,
        aspectRatio: true,
        flip: true,
        screenshot: false,
        setting: true,
        hotkey: true,
        pip: false,
        mutex: true,
        backdrop: true,
        fullscreen: true,
        fullscreenWeb: true,
        miniProgressBar: true,
        playsInline: true,
        lock: true,
        fastForward: true,
        autoOrientation: true,
        moreVideoAttr: {
          playsInline: true,
          preload: 'auto',
          disablePictureInPicture: true,
        },
      });
      if (cancelled) {
        player.destroy(false);
        return;
      }
      art = player;
      artRef.current = player;
      player.proxy(player.template.$player, 'contextmenu', (event: any) => {
        event.preventDefault();
      });

      const syncLoaded = () => syncLoadedBarRef.current(player);
      const failPlayer = () => {
        if (hasErrorRef.current) return;
        hasErrorRef.current = true;
        try {
          player.pause();
        } catch {}
        syncLoaded();
        callbacksRef.current.onError?.();
      };
      player.on('ready', () => {
        if (hasErrorRef.current) return;
        reportSize(player);
        syncLoaded();
        callbacksRef.current.onReady?.();
      });
      player.on('video:loadedmetadata', () => {
        if (hasErrorRef.current) return;
        reportSize(player);
        syncLoaded();
        callbacksRef.current.onReady?.();
      });
      player.on('video:loadeddata', () => {
        if (isUndecodableVideoTrack(player.video)) {
          failPlayer();
          return;
        }
        reportSize(player);
        syncLoaded();
      });
      player.on('video:progress', syncLoaded);
      player.on('video:canplay', () => {
        if (isUndecodableVideoTrack(player.video)) {
          failPlayer();
          return;
        }
        if (hasErrorRef.current) return;
        syncLoaded();
        callbacksRef.current.onReady?.();
      });
      player.on('video:canplaythrough', syncLoaded);
      player.on('video:timeupdate', syncLoaded);
      player.on('video:seeked', syncLoaded);
      player.on('video:waiting', syncLoaded);
      player.on('video:suspend', syncLoaded);
      player.on('video:stalled', syncLoaded);
      player.on('error', failPlayer);
      player.on('video:error', failPlayer);
    };

    if (cachedArtplayerCtor) {
      mountPlayer(cachedArtplayerCtor);
    } else {
      void loadArtplayerCtor()
        .then((ArtplayerCtor) => {
          mountPlayer(ArtplayerCtor);
        })
        .catch((err) => {
          console.warn('[ArtPlayerPreview] Failed to load artplayer, falling back to native video:', err);
          if (!cancelled) {
            setFallbackNative(true);
          }
        });
    }

    return () => {
      cancelled = true;
      artRef.current = null;
      art?.destroy(false);
    };
  }, [url, autoplay, muted, theme, locale]);

  const loadClassName =
    loadVisualState === 'loading'
      ? 'is-loading-data'
      : loadVisualState === 'indeterminate'
        ? 'is-loading-indeterminate'
        : '';

  return (
    <div
      ref={shellRef}
      className={`tb-artplayer-shell ${loadClassName} ${className ?? ''}`.trim()}
      style={box ? { width: box.width, height: box.height } : undefined}
      onClick={(e) => e.stopPropagation()}
      onContextMenu={(e) => {
        e.preventDefault();
        e.stopPropagation();
      }}
    >
      {fallbackNative ? (
        <video
          src={url}
          autoPlay={autoplay}
          muted={muted}
          controls
          playsInline
          style={{ width: '100%', height: '100%', objectFit: 'contain' }}
          onLoadedMetadata={(e) => {
            const v = e.currentTarget;
            const size = { width: v.videoWidth, height: v.videoHeight };
            if (url && size.width > 0 && size.height > 0) {
              videoSizeByUrl.set(url, size);
            }
            videoSizeRef.current = size;
            applyFitRef.current();
            callbacksRef.current.onLoadedMetadata?.({
              width: v.videoWidth,
              height: v.videoHeight,
              duration: v.duration,
            });
          }}
          onLoadedData={(e) => {
            if (isUndecodableVideoTrack(e.currentTarget)) {
              e.currentTarget.pause();
              callbacksRef.current.onError?.();
            }
          }}
          onCanPlay={(e) => {
            if (isUndecodableVideoTrack(e.currentTarget)) {
              e.currentTarget.pause();
              callbacksRef.current.onError?.();
              return;
            }
            callbacksRef.current.onReady?.();
          }}
          onError={() => callbacksRef.current.onError?.()}
        />
      ) : (
        <div ref={containerRef} className="tb-artplayer" />
      )}
    </div>
  );
};

export default React.memo(ArtPlayerPreview);

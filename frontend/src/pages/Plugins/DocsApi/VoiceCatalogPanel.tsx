/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useEffect, useMemo, useRef, useState } from 'react';
import { Check, Copy, Play, Search, Square, Volume2, X } from 'lucide-react';
import { copyToClipboard } from '../../../utils/clipboard';
import {
  VOICE_CATALOG_DOUBAO_TTS_2,
  VOICE_CATALOG_DOUBAO_TTS_3,
  VOICE_CATALOG_QWEN_AUDIO_TTS_3_1,
  fetchVoiceCatalogs,
  getCachedVoiceCatalogs,
  type VoiceCatalogItem,
  type VoiceCatalogs,
} from '../components/scheme/voiceLibrary';

type VoiceTab = 'v3' | 'v2' | 'qwen';
type DocsTranslateFn = (key: string, defaultValue?: string) => string;

const TAB_CATALOG_MAP: Record<VoiceTab, string> = {
  v3: VOICE_CATALOG_DOUBAO_TTS_3,
  v2: VOICE_CATALOG_DOUBAO_TTS_2,
  qwen: VOICE_CATALOG_QWEN_AUDIO_TTS_3_1,
};

const VoiceCatalogPanel: React.FC<{ t: DocsTranslateFn; defaultTab?: VoiceTab }> = ({
  t,
  defaultTab = 'v3',
}) => {
  const [tab, setTab] = useState<VoiceTab>(defaultTab);
  const [scene, setScene] = useState<string>('ALL');
  const [query, setQuery] = useState('');
  const [catalog, setCatalog] = useState<VoiceCatalogs | null>(() => getCachedVoiceCatalogs());
  const [loadFailed, setLoadFailed] = useState(false);
  const [copiedId, setCopiedId] = useState<string | null>(null);
  const [playingId, setPlayingId] = useState<string | null>(null);
  const audioRef = useRef<HTMLAudioElement | null>(null);
  const copyTimerRef = useRef<number | null>(null);

  useEffect(() => {
    let active = true;
    if (!catalog) {
      fetchVoiceCatalogs()
        .then((data) => {
          if (active) setCatalog(data);
        })
        .catch(() => {
          if (active) setLoadFailed(true);
        });
    }
    return () => {
      active = false;
      if (copyTimerRef.current !== null) window.clearTimeout(copyTimerRef.current);
      if (audioRef.current) {
        audioRef.current.pause();
        audioRef.current = null;
      }
    };
  }, [catalog]);

  const stopAudio = () => {
    if (audioRef.current) {
      audioRef.current.pause();
      audioRef.current.currentTime = 0;
    }
    setPlayingId(null);
  };

  const list = useMemo(
    () => (catalog ? catalog[TAB_CATALOG_MAP[tab]] || [] : []),
    [catalog, tab],
  );

  const scenes = useMemo(() => {
    const uniq = new Set<string>();
    list.forEach((v) => {
      if (v.scene) uniq.add(v.scene);
    });
    return Array.from(uniq);
  }, [list]);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    return list.filter((v) => {
      if (scene !== 'ALL' && v.scene !== scene) return false;
      if (!q) return true;
      return (
        v.id.toLowerCase().includes(q) ||
        v.name.toLowerCase().includes(q) ||
        (v.langs || '').toLowerCase().includes(q) ||
        (v.scene || '').toLowerCase().includes(q)
      );
    });
  }, [list, scene, query]);

  const handleCopy = async (id: string) => {
    if (!(await copyToClipboard(id))) return;
    if (copyTimerRef.current !== null) window.clearTimeout(copyTimerRef.current);
    setCopiedId(id);
    copyTimerRef.current = window.setTimeout(() => setCopiedId(null), 1500);
  };

  const handleTogglePlay = (item: VoiceCatalogItem) => {
    if (!item.trial_url) return;
    if (playingId === item.id) {
      stopAudio();
      return;
    }
    stopAudio();
    const audio = new Audio(item.trial_url);
    audioRef.current = audio;
    setPlayingId(item.id);
    const clear = () => setPlayingId((cur) => (cur === item.id ? null : cur));
    audio.onended = clear;
    audio.onerror = clear;
    audio.play().catch(clear);
  };

  const sceneLabel = (sc: string) => t(`voice_catalog.scenes.${sc}`, sc);

  return (
    <div className="my-5 rounded-xl border border-[#e4e4e7] dark:border-[#1f1f23] bg-white dark:bg-[#141414] overflow-hidden">
      <div className="flex flex-wrap items-center justify-between gap-2 px-4 py-2.5 border-b border-[#e4e4e7] dark:border-[#1f1f23] bg-black/[0.02] dark:bg-white/[0.03]">
        <div className="flex items-center gap-2 text-xs font-semibold text-zinc-900 dark:text-zinc-100">
          <Volume2 className="w-3.5 h-3.5 text-zinc-500" />
          <span>{t('voice_catalog.title', '完整音色库（点击 ID 复制）')}</span>
        </div>
        <div className="flex items-center gap-1 p-0.5 rounded-lg bg-black/[0.04] dark:bg-white/[0.06]">
          {([
            ['v3', 'TTS 3.0'],
            ['v2', 'TTS 2.0 / 1.0'],
            ['qwen', 'Qwen 3.1'],
          ] as const).map(([key, label]) => (
            <button
              key={key}
              type="button"
              onClick={() => {
                setTab(key);
                setScene('ALL');
                stopAudio();
              }}
              className={`px-2.5 py-1 text-[11px] font-medium rounded-md transition-colors cursor-pointer ${
                tab === key
                  ? 'bg-white dark:bg-zinc-800 text-zinc-950 dark:text-zinc-50 shadow-xs'
                  : 'text-zinc-500 hover:text-zinc-800 dark:text-zinc-400 dark:hover:text-zinc-200'
              }`}
            >
              {label}{catalog ? ` (${(catalog[TAB_CATALOG_MAP[key]] || []).length})` : ''}
            </button>
          ))}
        </div>
      </div>

      <div className="px-4 py-2.5 border-b border-[#e4e4e7] dark:border-[#1f1f23] flex flex-col gap-2">
        <div className="relative">
          <Search className="w-3.5 h-3.5 text-zinc-400 absolute left-2.5 top-1/2 -translate-y-1/2 pointer-events-none" />
          <input
            type="text"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder={t('voice_catalog.search', '搜索名称、音色 ID、语种或场景...')}
            className="w-full pl-8 pr-7 py-1.5 text-xs rounded-md border border-[#e4e4e7] dark:border-[#27272a] bg-zinc-50/70 dark:bg-zinc-900/60 text-zinc-900 dark:text-zinc-100 placeholder:text-zinc-400 focus:outline-none focus:border-zinc-400 dark:focus:border-zinc-500"
          />
          {query && (
            <button
              type="button"
              onClick={() => setQuery('')}
              aria-label="clear"
              className="absolute right-2 top-1/2 -translate-y-1/2 text-zinc-400 hover:text-zinc-700 dark:hover:text-zinc-200 cursor-pointer"
            >
              <X className="w-3.5 h-3.5" />
            </button>
          )}
        </div>
        <div className="flex flex-wrap items-center gap-1.5">
          {['ALL', ...scenes].map((sc) => (
            <button
              key={sc}
              type="button"
              onClick={() => setScene(sc)}
              className={`px-2 py-0.5 text-[11px] rounded-full border transition-colors cursor-pointer ${
                scene === sc
                  ? 'border-zinc-900 dark:border-zinc-100 bg-zinc-900 dark:bg-zinc-100 text-white dark:text-zinc-950 font-medium'
                  : 'border-[#e4e4e7] dark:border-[#27272a] text-zinc-600 dark:text-zinc-400 hover:border-zinc-400'
              }`}
            >
              {sc === 'ALL' ? `${t('voice_catalog.all', '全部')} (${list.length})` : sceneLabel(sc)}
            </button>
          ))}
          <span className="ml-auto text-[11px] text-zinc-400 tabular-nums">
            {filtered.length}/{list.length}
          </span>
        </div>
      </div>

      <div className="p-3 max-h-80 overflow-y-auto docs-sidebar-scroll">
        {loadFailed ? (
          <div className="py-8 text-center text-xs text-zinc-400">{t('voice_catalog.load_failed', '音色库加载失败')}</div>
        ) : !catalog ? (
          <div className="py-8 text-center text-xs text-zinc-400">...</div>
        ) : filtered.length === 0 ? (
          <div className="py-8 text-center text-xs text-zinc-400">{t('voice_catalog.empty', '未匹配到音色')}</div>
        ) : (
          <div className="grid grid-cols-1 sm:grid-cols-2 gap-2">
            {filtered.map((item) => {
              const isCopied = copiedId === item.id;
              const isPlaying = playingId === item.id;
              const gender = item.gender === 'female' ? t('voice_catalog.female', '女') : item.gender === 'male' ? t('voice_catalog.male', '男') : '';
              return (
                <div
                  key={item.id}
                  className="flex flex-col gap-1.5 px-2.5 py-2 rounded-lg border border-[#e4e4e7] dark:border-[#222226] bg-zinc-50/40 dark:bg-white/[0.02] hover:border-zinc-300 dark:hover:border-zinc-700 transition-colors"
                >
                  <div className="flex items-center justify-between gap-2 min-w-0">
                    <div className="flex items-center gap-1.5 min-w-0">
                      <span className="text-xs font-medium text-zinc-900 dark:text-zinc-100 truncate">{item.name}</span>
                      {gender && (
                        <span className="shrink-0 px-1.5 py-0.5 text-[10px] leading-none rounded bg-black/[0.05] dark:bg-white/[0.08] text-zinc-600 dark:text-zinc-300">
                          {gender}
                        </span>
                      )}
                      {item.scene && (
                        <span className="shrink-0 px-1.5 py-0.5 text-[10px] leading-none rounded bg-black/[0.04] dark:bg-white/[0.06] text-zinc-500 dark:text-zinc-400">
                          {sceneLabel(item.scene)}
                        </span>
                      )}
                      {item.langs && <span className="text-[10px] text-zinc-400 truncate">{item.langs}</span>}
                    </div>
                    {item.trial_url && (
                      <button
                        type="button"
                        onClick={() => handleTogglePlay(item)}
                        title={isPlaying ? t('voice_catalog.stop', '停止') : t('voice_catalog.play', '试听')}
                        className={`shrink-0 inline-flex items-center gap-1 px-1.5 py-0.5 rounded text-[10px] transition-colors cursor-pointer ${
                          isPlaying
                            ? 'bg-zinc-900 dark:bg-zinc-100 text-white dark:text-zinc-950'
                            : 'text-zinc-500 hover:text-zinc-900 dark:text-zinc-400 dark:hover:text-zinc-100 hover:bg-black/[0.05] dark:hover:bg-white/[0.08]'
                        }`}
                      >
                        {isPlaying ? <Square className="w-2.5 h-2.5 fill-current" /> : <Play className="w-2.5 h-2.5 fill-current" />}
                        <span>{isPlaying ? t('voice_catalog.stop', '停止') : t('voice_catalog.play', '试听')}</span>
                      </button>
                    )}
                  </div>
                  <button
                    type="button"
                    onClick={() => handleCopy(item.id)}
                    title={isCopied ? t('copied', '已复制') : t('copy', '复制')}
                    className="group flex items-center justify-between gap-2 w-full px-2 py-1 rounded bg-white dark:bg-zinc-900/80 border border-[#ececef] dark:border-[#242429] hover:border-zinc-400 dark:hover:border-zinc-600 text-left transition-colors cursor-pointer"
                  >
                    <span className="text-[11px] font-mono text-zinc-700 dark:text-zinc-300 truncate">{item.id}</span>
                    <span className={`shrink-0 inline-flex items-center gap-1 text-[10px] ${isCopied ? 'text-emerald-600 dark:text-emerald-400 font-medium' : 'text-zinc-400 group-hover:text-zinc-700 dark:group-hover:text-zinc-200'}`}>
                      {isCopied ? <Check className="w-3 h-3" /> : <Copy className="w-3 h-3" />}
                      <span>{isCopied ? t('copied', '已复制') : t('copy', '复制')}</span>
                    </span>
                  </button>
                </div>
              );
            })}
          </div>
        )}
      </div>
    </div>
  );
};

export default VoiceCatalogPanel;

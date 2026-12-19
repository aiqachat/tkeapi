/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use futures::StreamExt;

/// 并发获取所有远程多媒体 URL (视频/音频) 的时长之和（25 秒全局超时兜底，流式 Range 解析）
/// 若媒体资源无法访问 (如 404/网络异常)，返回明确错误提示，避免无谓转给上游浪费资源
pub async fn sum_remote_media_duration(
    _client: &reqwest::Client,
    urls: &[String],
    require_all: bool,
) -> Result<f64, String> {
    if urls.is_empty() {
        return Ok(0.0);
    }
    if require_all && urls.iter().any(|u| !u.starts_with("http://") && !u.starts_with("https://")) {
        return Err("参考媒体地址无法探测时长".to_string());
    }
    let probe = async {
        let futs = urls
            .iter()
            .filter(|u| u.starts_with("http://") || u.starts_with("https://"))
            .map(|u| probe_media_duration(u));
        let durations = futures::future::try_join_all(futs).await?;
        if require_all && durations.iter().any(|duration| !duration.is_finite() || *duration <= 0.0) {
            return Err("参考媒体时长无法确认".to_string());
        }
        let total: f64 = durations.into_iter().sum();
        if require_all && !total.is_finite() { return Err("参考媒体总时长无效".to_string()); }
        Ok(total)
    };
    tokio::time::timeout(std::time::Duration::from_secs(25), probe)
        .await
        .map_err(|_| "探测参考媒体资源超时，请确保资源可正常公开访问".to_string())?
}

/// 流式拉取指定 Range，最多 32KB。`done` 成立即停，避免下完整文件。
async fn fetch_range(
    url: &str,
    range: &str,
    done: fn(&[u8]) -> bool,
) -> Result<(Option<u64>, Vec<u8>), String> {
    if !crate::services::http_client::is_safe_outbound_url_fast(url) {
        return Err("参考媒体资源地址受限，请提供可公开访问的 HTTP/HTTPS 链接".to_string());
    }
    let resp = crate::services::http_client::safe_outbound_client()
        .get(url)
        .header("Range", range)
        .header(
            "User-Agent",
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36",
        )
        .timeout(std::time::Duration::from_secs(10))
        .send()
        .await
        .map_err(|_| format!("参考媒体资源连接失败，请确认链接可公开访问: {}", url))?;

    let status = resp.status().as_u16();
    if status != 200 && status != 206 {
        crate::relay_debug!(
            "[MediaDuration] HTTP 状态码非预期: {} 状态码={}",
            url,
            status
        );
        return Err(format!("参考媒体资源无法访问 (HTTP {}): {}", status, url));
    }

    let total = resp
        .headers()
        .get("content-range")
        .and_then(|v| v.to_str().ok())
        .and_then(|cr| cr.split('/').next_back()?.trim().parse::<u64>().ok());

    let mut buf = Vec::with_capacity(8192);
    let mut stream = resp.bytes_stream();
    while let Some(chunk_res) = stream.next().await {
        let chunk = match chunk_res {
            Ok(c) => c,
            Err(e) => return Err(format!("参考媒体资源读取中断: {} ({})", url, e)),
        };
        buf.extend_from_slice(&chunk);
        if done(&buf) || buf.len() >= 32768 {
            break;
        }
    }
    Ok((total, buf))
}

/// HTTP Range 流式探测单个远程多媒体(视频/音频)时长，解析出 duration 立即终止连接
async fn probe_media_duration(url: &str) -> Result<f64, String> {
    let start = std::time::Instant::now();

    // 1. 发起头部 Range 请求，拉取并流式解析前 32KB
    let (total_size, head_buf) =
        match fetch_range(url, "bytes=0-32767", |b| parse_media_duration(b).is_some()).await {
            Ok(res) => res,
            Err(err) => {
                crate::relay_debug!("[MediaDuration] 头部请求异常: {}", err);
                return Err(err);
            }
        };
    let dur = parse_media_duration(&head_buf).unwrap_or(0.0);

    if dur > 0.0 {
        crate::relay_debug!(
            "[MediaDuration] 头部解析成功: {} 时长={} 耗时={:?}",
            url,
            dur,
            start.elapsed()
        );
        return Ok(dur);
    }

    // 2. 头部没有 moov 时再读尾部 32KB。解析不到就失败，不能按固定秒数继续计费。
    if let Some(total) = total_size {
        if total > 32768 {
            let range = format!("bytes={}-{}", total - 32768, total - 1);
            let (_, tail) =
                fetch_range(url, &range, |b| parse_media_duration(b).is_some()).await?;
            let tail_dur = parse_media_duration(&tail).unwrap_or(0.0);
            if tail_dur > 0.0 {
                crate::relay_debug!(
                    "[MediaDuration] 尾部解析成功: {} 时长={} 耗时={:?}",
                    url,
                    tail_dur,
                    start.elapsed()
                );
                return Ok(tail_dur);
            }
        }
    }

    Err("参考媒体时长解析失败".to_string())
}

/// 从多媒体前置二进制数据解析时长 (秒)
/// 支持 MP4 (moov.mvhd), WebM (EBML Segment Info), WAV, MP3
fn parse_media_duration(data: &[u8]) -> Option<f64> {
    parse_mp4_duration(data)
        .or_else(|| parse_webm_duration(data))
        .or_else(|| parse_wav_duration(data))
        .or_else(|| parse_mp3_duration(data))
        .or_else(|| parse_avi_duration(data))
        .or_else(|| parse_flv_duration(data))
}

/// MP4 / MOV 的时长都在 `mvhd`。尾部 Range 常常从 `mdat` 中间切开，所以直接找 `mvhd`。
pub(crate) fn parse_mp4_duration(data: &[u8]) -> Option<f64> {
    let mut i = 0;
    while i + 32 <= data.len() {
        if data.get(i + 4..i + 8) == Some(b"mvhd".as_slice()) {
            if let Some(dur) = mvhd_secs(&data[i..]) {
                return Some(dur);
            }
        }
        i += 1;
    }
    None
}

fn mvhd_secs(box_data: &[u8]) -> Option<f64> {
    if box_data.len() < 32 || box_data.get(4..8) != Some(b"mvhd".as_slice()) {
        return None;
    }
    let size = u32::from_be_bytes(box_data[..4].try_into().ok()?);
    let version = box_data[8];
    let (timescale, duration, rate_at) = if version == 0 && size == 108 {
        (
            u32::from_be_bytes(box_data[20..24].try_into().ok()?) as f64,
            u32::from_be_bytes(box_data[24..28].try_into().ok()?) as f64,
            28,
        )
    } else if version == 1 && size == 120 && box_data.len() >= 44 {
        (
            u32::from_be_bytes(box_data[28..32].try_into().ok()?) as f64,
            u64::from_be_bytes(box_data[32..40].try_into().ok()?) as f64,
            40,
        )
    } else {
        return None;
    };
    if timescale <= 0.0 || duration <= 0.0 {
        return None;
    }
    let rate = u32::from_be_bytes(box_data[rate_at..rate_at + 4].try_into().ok()?);
    (rate == 0x0001_0000).then_some(duration / timescale)
}

/// 解析 WebM / Matroska EBML 中的 Duration
fn parse_webm_duration(data: &[u8]) -> Option<f64> {
    if data.len() < 4 || &data[..4] != b"\x1A\x45\xDF\xA3" {
        return None;
    }
    let mut i = 0;
    let mut timecode_scale = 1_000_000.0f64; // WebM 默认 1ms
    while i + 4 < data.len() {
        // Segment Info 元素 ID: 0x1549A966
        if i + 4 <= data.len() && &data[i..i + 4] == b"\x15\x49\xA9\x66" {
            i += 4;
            let (_, vint_len) = parse_ebml_vint(&data[i..])?;
            i += vint_len;
            let info_end = (i + 4096).min(data.len());
            while i + 2 < info_end {
                // TimecodeScale ID: 0x2AD7B1
                if i + 3 <= data.len() && &data[i..i + 3] == b"\x2A\xD7\xB1" {
                    i += 3;
                    let (val_size, vlen) = parse_ebml_vint(&data[i..])?;
                    i += vlen;
                    let vs = val_size as usize;
                    if i + vs <= data.len() && vs <= 8 {
                        let mut b = [0u8; 8];
                        b[8 - vs..].copy_from_slice(&data[i..i + vs]);
                        timecode_scale = u64::from_be_bytes(b) as f64;
                    }
                    i += vs;
                    continue;
                }
                // Duration ID: 0x4489 (Float)
                if &data[i..i + 2] == b"\x44\x89" {
                    i += 2;
                    let (val_size, vlen) = parse_ebml_vint(&data[i..])?;
                    i += vlen;
                    let vs = val_size as usize;
                    if i + vs <= data.len() {
                        let raw_dur = if vs == 4 {
                            f32::from_be_bytes(data[i..i + 4].try_into().ok()?) as f64
                        } else if vs == 8 {
                            f64::from_be_bytes(data[i..i + 8].try_into().ok()?)
                        } else {
                            return None;
                        };
                        let dur_secs = (raw_dur * timecode_scale) / 1_000_000_000.0;
                        if dur_secs > 0.0 {
                            return Some(dur_secs);
                        }
                    }
                    i += vs;
                    continue;
                }
                i += 1;
            }
            break;
        }
        i += 1;
    }
    None
}

/// 解析 AVI 格式的时长 (秒) (RIFF AVI LIST hdrl avih)
fn parse_avi_duration(data: &[u8]) -> Option<f64> {
    if data.len() < 12 || &data[..4] != b"RIFF" || &data[8..12] != b"AVI " {
        return None;
    }
    let mut offset = 12;
    while offset + 8 <= data.len() {
        let tag = &data[offset..offset + 4];
        let size = u32::from_le_bytes(data[offset + 4..offset + 8].try_into().ok()?) as usize;
        if tag == b"LIST" && offset + 12 <= data.len() && &data[offset + 8..offset + 12] == b"hdrl" {
            let mut sub = offset + 12;
            let end = (offset + 8 + size).min(data.len());
            while sub + 8 <= end {
                let sub_tag = &data[sub..sub + 4];
                let sub_size =
                    u32::from_le_bytes(data[sub + 4..sub + 8].try_into().ok()?) as usize;
                if sub_tag == b"avih" && sub + 24 <= end {
                    let us_per_frame =
                        u32::from_le_bytes(data[sub + 8..sub + 12].try_into().ok()?) as f64;
                    let total_frames =
                        u32::from_le_bytes(data[sub + 24..sub + 28].try_into().ok()?) as f64;
                    if us_per_frame > 0.0 && total_frames > 0.0 {
                        let dur = (us_per_frame * total_frames) / 1_000_000.0;
                        return Some(dur);
                    }
                }
                if sub_size == 0 {
                    break;
                }
                sub += 8 + ((sub_size + 1) & !1);
            }
        }
        if size == 0 {
            break;
        }
        offset += 8 + ((size + 1) & !1);
    }
    None
}

/// 解析 FLV onMetaData 中的 duration 属性
fn parse_flv_duration(data: &[u8]) -> Option<f64> {
    if data.len() < 9 || &data[..3] != b"FLV" {
        return None;
    }
    let key = b"duration";
    if let Some(pos) = data.windows(key.len()).position(|w| w == key) {
        let val_pos = pos + key.len();
        if val_pos + 9 <= data.len() && data[val_pos] == 0x00 {
            let dur = f64::from_be_bytes(data[val_pos + 1..val_pos + 9].try_into().ok()?);
            if dur > 0.0 && dur < 86400.0 {
                return Some(dur);
            }
        }
    }
    None
}

/// 解析 EBML 变长整数 (VINT)
fn parse_ebml_vint(data: &[u8]) -> Option<(u64, usize)> {
    if data.is_empty() {
        return None;
    }
    let first = data[0];
    let len = first.leading_zeros() as usize + 1;
    if len > 8 || len > data.len() {
        return None;
    }
    let mask = (1u8 << (8 - len)) - 1;
    let mut val = (first & mask) as u64;
    for &b in &data[1..len] {
        val = (val << 8) | (b as u64);
    }
    Some((val, len))
}

fn validate_media_url_fields(body: &serde_json::Value, fields: &[&str]) -> Result<(), String> {
    let selected = fields.iter().copied().find(|field| body.get(*field).is_some_and(|value| match value {
        serde_json::Value::Null => false,
        serde_json::Value::String(text) => !text.is_empty(),
        serde_json::Value::Array(items) => !items.is_empty(),
        _ => true,
    }));
    if let Some(field) = selected {
        let values = crate::relay::forward::collect_media_values(body, &[field]);
        let extracted = crate::relay::forward::collect_urls(body, &[field]);
        if values.is_empty() || values.len() != extracted.len() || body.get(field).and_then(|value| value.as_array()).is_some_and(|items| items.len() != values.len()) {
            return Err("参考媒体地址无法提取".to_string());
        }
    }
    Ok(())
}

/// 从请求体 JSON 中提取输入视频参考链接（专用于中继层媒体探测与计费时长计算）。
///
/// 【给开发者与 AI 的提示】：
/// 1. 采用全系统统一优先级短路提取顶层视频字段（videos > video_urls > video_url > reference_video_urls > reference_video_url），杜绝多字段累加误算未传给上游的数据；
/// 2. 顶层未命中时回退扫描 contents / content 多模态数组与 messages 上下文中的视频对象；
/// 3. 直属路径保留原有相邻去重；商户严格探测保留每个提交位置。
pub fn extract_request_video_urls(body: &serde_json::Value, require_all: bool) -> Result<Vec<String>, String> {
    // 1. 顶层标准视频字段：遵循全系统统一优先级（First-Hit-Wins），避免多字段累加误算未传给上游的数据
    let fields = ["videos", "video_urls", "video_url", "reference_video_urls"];
    let mut urls = crate::relay::forward::collect_urls(body, &fields);
    if require_all { validate_media_url_fields(body, &fields)?; }

    // 1b. 顶层未命中时检查 input 嵌套节点（如 ArkLin / 阿里百炼 input.video_url）
    if urls.is_empty() {
        if let Some(input) = body.get("input") {
            urls = crate::relay::forward::collect_urls(
                input,
                &["video_url", "video_urls", "videos", "url"],
            );
        }
    }

    // 2. 若顶层未命中，回退扫描 contents / content 多模态数组与 messages 上下文
    if urls.is_empty() {
        let mut scan_items = |arr: &[serde_json::Value]| -> Result<(), String> {
            for item in arr {
                let ty = item.get("type").and_then(|v| v.as_str()).unwrap_or("");
                if matches!(ty, "base_video" | "feature_video" | "video_url" | "video") {
                    let url = item
                        .get("video_url")
                        .and_then(|v| v.get("url").and_then(|s| s.as_str()))
                        .or_else(|| item.get("url").and_then(|s| s.as_str()))
                        .filter(|u| !u.is_empty());
                    if let Some(u) = url {
                        urls.push(u.to_string());
                    } else if require_all {
                        return Err("参考视频地址无法提取".to_string());
                    }
                }
            }
            Ok(())
        };

        for key in ["contents", "content"] {
            if let Some(arr) = body.get(key).and_then(|v| v.as_array()) {
                scan_items(arr)?;
            }
        }
        if let Some(messages) = body.get("messages").and_then(|m| m.as_array()) {
            for msg in messages {
                if let Some(arr) = msg.get("content").and_then(|c| c.as_array()) {
                    scan_items(arr)?;
                }
            }
        }
    }

    if !require_all { urls.dedup(); }
    Ok(urls)
}

/// 从请求体 JSON 中提取输入音频参考链接（专用于中继层媒体探测与计费时长计算）。
///
/// 【给开发者与 AI 的提示】：
/// 1. 采用全系统统一优先级短路提取顶层音频字段（audios > audio_urls > audio_url > reference_audio_urls > sounds），杜绝多字段累加误算；
/// 2. 顶层未命中时回退扫描 contents / content 多模态数组；
/// 3. 直属路径保留原有相邻去重；商户严格探测保留每个提交位置。
pub fn extract_request_audio_urls(body: &serde_json::Value, require_all: bool) -> Result<Vec<String>, String> {
    // 1. 顶层标准音频字段：遵循统一优先级（First-Hit-Wins），避免累加未传上游的字段
    let fields = ["audios", "audio_urls", "audio_url", "reference_audio_urls", "sounds"];
    let mut urls = crate::relay::forward::collect_urls(body, &fields);
    if require_all { validate_media_url_fields(body, &fields)?; }

    // 2. 若顶层未命中，回退扫描 contents / content 多模态数组
    if urls.is_empty() {
        for key in ["contents", "content"] {
            if let Some(arr) = body.get(key).and_then(|v| v.as_array()) {
                for item in arr {
                    let ty = item.get("type").and_then(|v| v.as_str()).unwrap_or("");
                    if matches!(ty, "reference_audio" | "audio_url" | "audio") {
                        let url = item
                            .get("audio_url")
                            .and_then(|v| v.get("url").and_then(|s| s.as_str()))
                            .or_else(|| item.get("url").and_then(|s| s.as_str()))
                            .filter(|u| !u.is_empty());
                        if let Some(u) = url {
                            urls.push(u.to_string());
                        } else if require_all {
                            return Err("参考音频地址无法提取".to_string());
                        }
                    }
                }
            }
        }
    }

    if require_all {
        if let Some(messages) = body.get("messages").and_then(|m| m.as_array()) {
            let has_other_audio = !urls.is_empty();
            for item in messages.iter().filter_map(|msg| msg.get("content").and_then(|content| content.as_array())).flatten() {
                let ty = item.get("type").and_then(|v| v.as_str()).unwrap_or("");
                if matches!(ty, "reference_audio" | "audio_url" | "audio") {
                    if has_other_audio { return Err("参考音频来源不明确".to_string()); }
                    let url = item.get("audio_url").and_then(|v| v.get("url").and_then(|s| s.as_str()))
                        .or_else(|| item.get("url").and_then(|s| s.as_str())).filter(|u| !u.is_empty())
                        .ok_or_else(|| "参考音频地址无法提取".to_string())?;
                    urls.push(url.to_string());
                }
            }
        }
    }

    if !require_all { urls.dedup(); }
    Ok(urls)
}

/// 解析标准 WAV 标头中的时长 (秒) (RIFF WAVE fmt + data)
fn parse_wav_duration(data: &[u8]) -> Option<f64> {
    if data.len() < 44 || &data[..4] != b"RIFF" || &data[8..12] != b"WAVE" {
        return None;
    }
    let mut offset = 12;
    let mut byte_rate = 0u32;
    let mut data_size = 0u32;

    while offset + 8 <= data.len() {
        let tag = &data[offset..offset + 4];
        let size = u32::from_le_bytes(data[offset + 4..offset + 8].try_into().ok()?);
        if tag == b"fmt " && offset + 16 <= data.len() {
            byte_rate = u32::from_le_bytes(data[offset + 16..offset + 20].try_into().ok()?);
        } else if tag == b"data" {
            data_size = size;
            break;
        }
        offset += 8 + (size as usize);
    }

    if byte_rate > 0 && data_size > 0 {
        Some(data_size as f64 / byte_rate as f64)
    } else {
        None
    }
}

/// 解析标准 MP3 帧头获取比特率并估算时长 (秒)
fn parse_mp3_duration(data: &[u8]) -> Option<f64> {
    // 简单检测同步字 0xFFE0 并结合 Content-Length 估算，或从 Xing / Info 头部获取帧数
    let mut i = 0;
    while i + 4 <= data.len() {
        if data[i] == 0xFF && (data[i + 1] & 0xE0) == 0xE0 {
            let version = (data[i + 1] >> 3) & 0x03;
            let layer = (data[i + 1] >> 1) & 0x03;
            let bitrate_idx = (data[i + 2] >> 4) & 0x0F;
            let samplerate_idx = (data[i + 2] >> 2) & 0x03;
            if version == 3 && layer == 1 && bitrate_idx != 0 && bitrate_idx != 15 {
                // MPEG-1 Layer 3 比特率表 (kbps)
                const BITRATES: [u32; 16] = [
                    0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 0,
                ];
                let kbps = BITRATES[bitrate_idx as usize];
                if kbps > 0 {
                    // 若首帧内嵌 Xing/Info 头且标明总帧数
                    let xing_offset = i + 36;
                    if xing_offset + 8 <= data.len()
                        && (&data[xing_offset..xing_offset + 4] == b"Xing"
                            || &data[xing_offset..xing_offset + 4] == b"Info")
                    {
                        let flags = u32::from_be_bytes(
                            data[xing_offset + 4..xing_offset + 8].try_into().ok()?,
                        );
                        if (flags & 0x01) != 0 && xing_offset + 12 <= data.len() {
                            let frames = u32::from_be_bytes(
                                data[xing_offset + 8..xing_offset + 12].try_into().ok()?,
                            );
                            const SAMPLE_RATES: [u32; 4] = [44100, 48000, 32000, 0];
                            let sr = SAMPLE_RATES[samplerate_idx as usize];
                            if sr > 0 {
                                return Some((frames as f64 * 1152.0) / sr as f64);
                            }
                        }
                    }
                }
            }
        }
        i += 1;
    }
    None
}

/// 与时长探测同一条 Range。读到宽高即停，头没有再读尾 32KB。
pub async fn probe_remote_video_wh(url: &str) -> Result<(i64, i64), String> {
    let (total, head) =
        fetch_range(url, "bytes=0-32767", |b| parse_mp4_video_wh(b).is_some()).await?;
    if let Some(wh) = parse_mp4_video_wh(&head) {
        return Ok(wh);
    }
    if let Some(total) = total {
        if total > 32768 {
            let range = format!("bytes={}-{}", total - 32768, total - 1);
            if let Ok((_, tail)) =
                fetch_range(url, &range, |b| parse_mp4_video_wh(b).is_some()).await
            {
                if let Some(wh) = parse_mp4_video_wh(&tail) {
                    return Ok(wh);
                }
            }
        }
    }
    Err("未能从成片头尾解析到分辨率".to_string())
}

pub struct ProbedVideoSource {
    pub duration: f64,
    pub width: i64,
    pub height: i64,
}

/// 探测参考视频的真实时长与画面宽高（头 32KB 未齐全时补读尾 32KB，缺一即报错，不按默认秒数放行）
pub async fn probe_video_source(url: &str) -> Result<ProbedVideoSource, String> {
    let (total, head) = fetch_range(url, "bytes=0-32767", |b| {
        parse_media_duration(b).is_some() && parse_mp4_video_wh(b).is_some()
    })
    .await?;
    let mut dur = parse_media_duration(&head).filter(|&d| d > 0.0);
    let mut wh = parse_mp4_video_wh(&head);
    if (dur.is_none() || wh.is_none()) && total.is_some_and(|t| t > 32768) {
        let t = total.unwrap();
        let range = format!("bytes={}-{}", t - 32768, t - 1);
        if let Ok((_, tail)) = fetch_range(url, &range, |b| {
            parse_media_duration(b).is_some() && parse_mp4_video_wh(b).is_some()
        })
        .await
        {
            if dur.is_none() {
                dur = parse_media_duration(&tail).filter(|&d| d > 0.0);
            }
            if wh.is_none() {
                wh = parse_mp4_video_wh(&tail);
            }
        }
    }
    match (dur, wh) {
        (Some(duration), Some((width, height))) => Ok(ProbedVideoSource {
            duration,
            width,
            height,
        }),
        _ => Err("无法确认参考视频的时长和分辨率".to_string()),
    }
}

/// 视频轨宽高。`tkhd` 为 16.16；火山增强成片常把 `tkhd` 宽写成 0，这时回退 `stsd` 视频 sample entry
/// （`avc1`/`hvc1`/`hev1` 与带 Alpha 的 ProRes 4444 `ap4h`/`ap4x`；Seedance MOV 与抠图转 MOV 属后者）。
pub(crate) fn parse_mp4_video_wh(data: &[u8]) -> Option<(i64, i64)> {
    (0..data.len().saturating_sub(35)).find_map(|i| match &data[i + 4..i + 8] {
        b"tkhd" => tkhd_wh(&data[i..]),
        b"avc1" | b"hvc1" | b"hev1" | b"ap4h" | b"ap4x" => visual_wh(&data[i..]),
        _ => None,
    })
}

fn visual_wh(box_data: &[u8]) -> Option<(i64, i64)> {
    if box_data.len() < 36 || box_data[8..14] != [0; 6] {
        return None;
    }
    let size = u32::from_be_bytes(box_data[..4].try_into().ok()?);
    if size < 36 {
        return None;
    }
    let w = u16::from_be_bytes(box_data[32..34].try_into().ok()?) as i64;
    let h = u16::from_be_bytes(box_data[34..36].try_into().ok()?) as i64;
    (w > 0 && h > 0).then_some((w, h))
}

fn tkhd_wh(box_data: &[u8]) -> Option<(i64, i64)> {
    if box_data.len() < 92 {
        return None;
    }
    let size = u32::from_be_bytes(box_data[..4].try_into().ok()?);
    let wh_off = match (box_data[8], size) {
        (0, 92) => 84,
        (1, 104) if box_data.len() >= 104 => 96,
        _ => return None,
    };
    let w = u32::from_be_bytes(box_data[wh_off..wh_off + 4].try_into().ok()?);
    let h = u32::from_be_bytes(box_data[wh_off + 4..wh_off + 8].try_into().ok()?);
    let w = ((w as f64) / 65536.0).round() as i64;
    let h = ((h as f64) / 65536.0).round() as i64;
    (w > 0 && h > 0).then_some((w, h))
}

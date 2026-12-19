/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 公版音色目录单一事实来源（SSOT）：
//! `CATALOGS` 表驱动注册，公开接口 `GET /api/v1/voice-catalogs` 零拷贝直出静态 JSON 字节（24h 强缓存），
//! 运行时不常驻完整 JSON DOM，仅缓存各目录 ID 集合用于校验。

use axum::body::Bytes;
use axum::http::{header, StatusCode};
use axum::response::IntoResponse;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::sync::LazyLock;

pub const CATALOG_DOUBAO_TTS_2: &str = "doubao_tts_2_0";
pub const CATALOG_DOUBAO_TTS_3: &str = "doubao_tts_3_0";
pub const CATALOG_QWEN_AUDIO_TTS_3_1: &str = "qwen_audio_tts_3_1";
pub const DEFAULT_SPEAKER: &str = "zh_female_vv_uranus_bigtts";
pub const DEFAULT_TTS_3_SPEAKER: &str = "multi_female_tuanzi_v3_uranus_bigtts";
pub const DEFAULT_QWEN_SPEAKER: &str = "longanhuan_v3.1";

#[derive(serde::Deserialize)]
struct VoiceIdItem<'a> {
    #[serde(borrow)]
    id: &'a str,
}

struct CatalogIndex {
    ids: HashSet<String>,
    first_id: Option<String>,
}

impl CatalogIndex {
    fn parse(raw: &str, name: &str) -> Self {
        let items: Vec<VoiceIdItem<'_>> = serde_json::from_str(raw).expect(name);
        let first_id = items.first().map(|v| v.id.to_string());
        let ids = items.into_iter().map(|v| v.id.to_string()).collect();
        Self { ids, first_id }
    }
}

struct CatalogSpec {
    id: &'static str,
    default_speaker: &'static str,
    raw_json: &'static str,
    index: &'static LazyLock<CatalogIndex>,
    validator: fn(&str) -> bool,
}

const DOUBAO_TTS_2_RAW: &str = include_str!("voice_data/doubao_tts_2_voices.json");
const DOUBAO_TTS_3_RAW: &str = include_str!("voice_data/doubao_tts_3_voices.json");
const QWEN_AUDIO_TTS_3_1_RAW: &str = include_str!("voice_data/qwen_audio_tts_3_1_voices.json");

static DOUBAO_TTS_2_IDX: LazyLock<CatalogIndex> =
    LazyLock::new(|| CatalogIndex::parse(DOUBAO_TTS_2_RAW, "doubao_tts_2_voices.json"));
static DOUBAO_TTS_3_IDX: LazyLock<CatalogIndex> =
    LazyLock::new(|| CatalogIndex::parse(DOUBAO_TTS_3_RAW, "doubao_tts_3_voices.json"));
static QWEN_AUDIO_TTS_3_1_IDX: LazyLock<CatalogIndex> =
    LazyLock::new(|| CatalogIndex::parse(QWEN_AUDIO_TTS_3_1_RAW, "qwen_audio_tts_3_1_voices.json"));

static CATALOGS: &[CatalogSpec] = &[
    CatalogSpec {
        id: CATALOG_DOUBAO_TTS_2,
        default_speaker: DEFAULT_SPEAKER,
        raw_json: DOUBAO_TTS_2_RAW,
        index: &DOUBAO_TTS_2_IDX,
        validator: is_stock_tts_2_speaker,
    },
    CatalogSpec {
        id: CATALOG_DOUBAO_TTS_3,
        default_speaker: DEFAULT_TTS_3_SPEAKER,
        raw_json: DOUBAO_TTS_3_RAW,
        index: &DOUBAO_TTS_3_IDX,
        validator: is_valid_tts_3_speaker,
    },
    CatalogSpec {
        id: CATALOG_QWEN_AUDIO_TTS_3_1,
        default_speaker: DEFAULT_QWEN_SPEAKER,
        raw_json: QWEN_AUDIO_TTS_3_1_RAW,
        index: &QWEN_AUDIO_TTS_3_1_IDX,
        validator: is_valid_qwen_speaker,
    },
];

/// 直接拼接静态 JSON 数组为单一响应体（免去运行时 parse + 重新序列化与常驻 DOM 树）
static CATALOGS_BYTES: LazyLock<Bytes> = LazyLock::new(|| {
    let cap: usize = CATALOGS.iter().map(|s| s.raw_json.len() + s.id.len() + 6).sum();
    let mut buf = String::with_capacity(cap + 2);
    buf.push('{');
    for (i, spec) in CATALOGS.iter().enumerate() {
        if i > 0 {
            buf.push(',');
        }
        buf.push('"');
        buf.push_str(spec.id);
        buf.push_str("\":");
        buf.push_str(spec.raw_json.trim());
    }
    buf.push('}');
    Bytes::from(buf)
});

fn catalog_spec(catalog: &str) -> &'static CatalogSpec {
    CATALOGS
        .iter()
        .find(|spec| spec.id == catalog)
        .unwrap_or(&CATALOGS[0])
}

/// 公开静态接口 `GET /api/v1/voice-catalogs`：零拷贝直出全量音色目录并附 24h 强缓存。
pub async fn get_voice_catalogs_public() -> impl IntoResponse {
    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "application/json; charset=utf-8"),
            (header::CACHE_CONTROL, "public, max-age=86400"),
        ],
        CATALOGS_BYTES.clone(),
    )
}

#[inline]
fn is_safe_speaker_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

pub fn is_stock_tts_2_speaker(id: &str) -> bool {
    let id = id.trim();
    !id.is_empty()
        && !id.starts_with("ICL_")
        && !id.starts_with("S_")
        && (id.contains("uranus_bigtts") || id.starts_with("saturn_"))
}

pub fn is_valid_tts_3_speaker(id: &str) -> bool {
    let id = id.trim();
    let is_legacy_bigtts =
        id.ends_with("_bigtts") && !id.starts_with("multi_") && !id.contains("_v3_");
    is_safe_speaker_id(id) && !id.starts_with("saturn_") && !is_legacy_bigtts
}

pub fn is_valid_qwen_speaker(id: &str) -> bool {
    is_safe_speaker_id(id.trim())
}

fn read_string(value: &Value, key: &str) -> String {
    value
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string()
}

fn parse_custom(value: &Value, spec: &CatalogSpec) -> (Vec<Value>, HashSet<String>) {
    let Some(arr) = value.get("custom").and_then(Value::as_array) else {
        return (Vec::new(), HashSet::new());
    };
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for item in arr {
        let (id, name) = if let Some(id) = item.as_str() {
            let s = id.trim().to_string();
            (s.clone(), s)
        } else {
            let id = read_string(item, "id");
            let name = read_string(item, "name");
            let name = if name.is_empty() { id.clone() } else { name };
            (id, name)
        };
        if !(spec.validator)(&id) || !seen.insert(id.clone()) {
            continue;
        }
        out.push(json!({ "id": id, "name": name }));
    }
    (out, seen)
}

fn is_known_speaker(spec: &CatalogSpec, custom_ids: &HashSet<String>, id: &str) -> bool {
    spec.index.ids.contains(id) || custom_ids.contains(id)
}

fn sanitize_allowlist(
    value: &Value,
    spec: &CatalogSpec,
    custom_ids: &HashSet<String>,
) -> Option<Vec<String>> {
    let filtered: Vec<String> = value
        .get("allowlist")
        .and_then(Value::as_array)?
        .iter()
        .filter_map(Value::as_str)
        .map(str::trim)
        .filter(|id| !id.is_empty() && is_known_speaker(spec, custom_ids, id))
        .map(str::to_string)
        .collect();
    (!filtered.is_empty()).then_some(filtered)
}

fn pick_default(
    requested: &str,
    spec: &CatalogSpec,
    allowlist: Option<&[String]>,
    custom_ids: &HashSet<String>,
) -> String {
    let is_allowed = |id: &str| match allowlist {
        Some(list) if !list.is_empty() => list.iter().any(|x| x == id),
        _ => is_known_speaker(spec, custom_ids, id),
    };
    if !requested.is_empty() && is_allowed(requested) {
        return requested.to_string();
    }
    if is_allowed(spec.default_speaker) {
        return spec.default_speaker.to_string();
    }
    allowlist
        .and_then(|list| list.first().cloned())
        .or_else(|| spec.index.first_id.clone())
        .unwrap_or_else(|| spec.default_speaker.to_string())
}

pub fn normalize_voice_library(value: Option<&Value>, scheme_type: &str) -> Option<Value> {
    if scheme_type != "audio" {
        return None;
    }
    let Some(value) = value.filter(|v| v.is_object()) else {
        return Some(json!({
            "enabled": true,
            "catalog": CATALOG_DOUBAO_TTS_2,
            "default": DEFAULT_SPEAKER,
            "custom": []
        }));
    };
    let enabled = value.get("enabled").and_then(Value::as_bool).unwrap_or(true);
    let spec = catalog_spec(&read_string(value, "catalog"));
    let (custom, custom_ids) = parse_custom(value, spec);
    let allowlist = sanitize_allowlist(value, spec, &custom_ids);
    let default = pick_default(
        &read_string(value, "default"),
        spec,
        allowlist.as_deref(),
        &custom_ids,
    );
    let mut out = json!({
        "enabled": enabled,
        "catalog": spec.id,
        "default": default,
        "custom": custom,
    });
    if let Some(list) = allowlist {
        out["allowlist"] = json!(list);
    }
    Some(out)
}

pub fn seed_scheme_voice_library(scheme: &mut Value) {
    let ty = scheme
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let Some(next) = normalize_voice_library(scheme.get("voice_library"), &ty) else {
        return;
    };
    if let Some(obj) = scheme.as_object_mut() {
        obj.insert("voice_library".into(), next);
    }
    strip_voice_param(scheme);
}

pub fn strip_voice_param(scheme: &mut Value) {
    if let Some(params) = scheme.get_mut("params") {
        strip_voice_from_params(params);
    }
}

pub fn strip_voice_from_params(params: &mut Value) {
    let Some(arr) = params.as_array_mut() else {
        return;
    };
    arr.retain(|p| {
        let key = p.get("key").and_then(Value::as_str).unwrap_or("");
        key != "voice" && key != "speaker"
    });
}

/// 模型 `voice_library` 缺失或 null 时继承方案；对象里 enabled=false 表示本模型关闭选择器。
pub fn resolve_model_library(model_conf: Option<&Value>, scheme: Option<&Value>) -> Option<Value> {
    let ty = scheme
        .and_then(|s| s.get("type"))
        .and_then(Value::as_str)
        .unwrap_or("");
    if let Some(own) = model_conf.and_then(|c| c.get("voice_library")).filter(|v| !v.is_null()) {
        if own.as_object().is_some_and(|obj| !obj.contains_key("catalog")) {
            if let Some(scheme_cat) = scheme
                .and_then(|s| s.get("voice_library"))
                .and_then(|vl| vl.get("catalog"))
                .and_then(Value::as_str)
            {
                let mut merged = own.clone();
                merged["catalog"] = json!(scheme_cat);
                return normalize_voice_library(Some(&merged), ty);
            }
        }
        return normalize_voice_library(Some(own), ty);
    }
    normalize_voice_library(scheme.and_then(|s| s.get("voice_library")), ty)
}

pub fn public_library_json(value: Option<Value>) -> Value {
    value.unwrap_or(Value::Null)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed_catalog(id: &str) -> Vec<Value> {
        let all: Value = serde_json::from_slice(&CATALOGS_BYTES).expect("catalogs json");
        all[id].as_array().cloned().expect("catalog array")
    }

    #[test]
    fn catalog_has_vivi_and_multilingual() {
        assert!(DOUBAO_TTS_2_IDX.ids.len() > 100);
        assert!(DOUBAO_TTS_2_IDX.ids.contains(DEFAULT_SPEAKER));
        assert!(DOUBAO_TTS_2_IDX.ids.contains("en_male_tim_uranus_bigtts"));
        assert!(!DOUBAO_TTS_2_IDX.ids.iter().any(|id| id.starts_with("ICL_")));
    }

    #[test]
    fn catalog_embeds_verified_official_media() {
        let voices = parsed_catalog(CATALOG_DOUBAO_TTS_2);
        let vivi = voices
            .iter()
            .find(|v| v.get("id").and_then(|x| x.as_str()) == Some(DEFAULT_SPEAKER))
            .expect("vivi");
        let avatar = vivi.get("avatar").and_then(|v| v.as_str()).unwrap_or("");
        let trial = vivi.get("trial_url").and_then(|v| v.as_str()).unwrap_or("");
        assert!(avatar.contains("portal/bigtts/avatar/vivi_v2.png"));
        assert!(trial.contains("portal/bigtts/zh_female_vv_uranus_bigtts.wav"));
        let shaoyu = voices
            .iter()
            .find(|v| {
                v.get("id").and_then(|x| x.as_str()) == Some("zh_female_gufengshaoyu_uranus_bigtts")
            })
            .expect("shaoyu");
        assert!(shaoyu
            .get("avatar")
            .and_then(|v| v.as_str())
            .is_some_and(|s| s.contains("古风少御2.png")));
        let yingzi = voices
            .iter()
            .find(|v| {
                v.get("id").and_then(|x| x.as_str())
                    == Some("zh_female_zhishuaiyingzi_uranus_bigtts")
            })
            .expect("yingzi");
        assert!(yingzi
            .get("trial_url")
            .and_then(|v| v.as_str())
            .is_some_and(|s| s.ends_with("zh_female_zhishuaiyingzi_uranus.mp3")));
        let with_avatar = voices
            .iter()
            .filter(|v| {
                v.get("avatar")
                    .and_then(|x| x.as_str())
                    .is_some_and(|s| !s.is_empty())
            })
            .count();
        let with_trial = voices
            .iter()
            .filter(|v| {
                v.get("trial_url")
                    .and_then(|x| x.as_str())
                    .is_some_and(|s| !s.is_empty())
            })
            .count();
        assert_eq!(with_avatar, voices.len());
        assert_eq!(with_trial, voices.len());
    }

    #[test]
    fn rejects_legacy_speakers() {
        assert!(is_stock_tts_2_speaker("zh_female_vv_uranus_bigtts"));
        assert!(!is_stock_tts_2_speaker(
            "zh_female_shuangkuaisisi_moon_bigtts"
        ));
        assert!(!is_stock_tts_2_speaker(
            "ICL_uranus_zh_female_aojiaonvyou_tob"
        ));
        assert!(!is_stock_tts_2_speaker("S_123"));
    }

    #[test]
    fn seed_only_audio_and_strips_voice_param() {
        let mut audio = json!({
            "type": "audio",
            "params": [{ "key": "voice", "options": ["a"] }, { "key": "speed", "default": 0 }]
        });
        seed_scheme_voice_library(&mut audio);
        assert_eq!(audio["voice_library"]["enabled"], json!(true));
        assert_eq!(
            audio["voice_library"]["catalog"],
            json!(CATALOG_DOUBAO_TTS_2)
        );
        assert_eq!(audio["voice_library"]["default"], json!(DEFAULT_SPEAKER));
        let keys: Vec<&str> = audio["params"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|p| p.get("key").and_then(|v| v.as_str()))
            .collect();
        assert_eq!(keys, vec!["speed"]);

        let mut chat = json!({ "type": "chat" });
        seed_scheme_voice_library(&mut chat);
        assert!(chat.get("voice_library").is_none());
    }

    #[test]
    fn model_inherit_override_and_off() {
        let scheme = json!({
            "type": "audio",
            "voice_library": {
                "enabled": true,
                "catalog": CATALOG_DOUBAO_TTS_2,
                "default": DEFAULT_SPEAKER
            }
        });
        let inherit = json!({});
        let off = json!({ "voice_library": { "enabled": false } });
        let ov = json!({
            "voice_library": {
                "enabled": true,
                "default": "zh_male_m191_uranus_bigtts"
            }
        });
        assert_eq!(
            resolve_model_library(Some(&inherit), Some(&scheme))
                .unwrap()
                .get("default")
                .and_then(|v| v.as_str()),
            Some(DEFAULT_SPEAKER)
        );
        assert_eq!(
            resolve_model_library(Some(&off), Some(&scheme))
                .unwrap()
                .get("enabled")
                .and_then(|v| v.as_bool()),
            Some(false)
        );
        assert_eq!(
            resolve_model_library(Some(&ov), Some(&scheme))
                .unwrap()
                .get("default")
                .and_then(|v| v.as_str()),
            Some("zh_male_m191_uranus_bigtts")
        );
    }

    #[test]
    fn allowlist_and_custom_drop_invalid() {
        let raw = json!({
            "enabled": true,
            "default": "zh_female_shuangkuaisisi_moon_bigtts",
            "allowlist": ["zh_female_vv_uranus_bigtts", "not-a-voice"],
            "custom": [
                { "id": "zh_male_dayi_uranus_bigtts", "name": "大壹 2.0" },
                { "id": "zh_female_x_moon_bigtts", "name": "旧版" }
            ]
        });
        let next = normalize_voice_library(Some(&raw), "audio").unwrap();
        assert_eq!(next["default"], json!(DEFAULT_SPEAKER));
        assert_eq!(next["allowlist"], json!([DEFAULT_SPEAKER]));
        let custom = next["custom"].as_array().unwrap();
        assert_eq!(custom.len(), 1);
        assert_eq!(custom[0]["id"], json!("zh_male_dayi_uranus_bigtts"));
    }

    #[test]
    fn qwen_audio_tts_3_1_catalog_and_disabled_voice_library() {
        let qwen_raw = json!({
            "enabled": true,
            "catalog": CATALOG_QWEN_AUDIO_TTS_3_1,
            "default": DEFAULT_QWEN_SPEAKER,
            "custom": [{ "id": "custom_voice_v3.1", "name": "自定义音色" }]
        });
        let normalized = normalize_voice_library(Some(&qwen_raw), "audio").unwrap();
        assert_eq!(normalized["catalog"], json!(CATALOG_QWEN_AUDIO_TTS_3_1));
        assert_eq!(normalized["default"], json!(DEFAULT_QWEN_SPEAKER));
        assert_eq!(normalized["custom"].as_array().unwrap().len(), 1);

        let next_scheme_raw = json!({
            "enabled": false,
            "catalog": CATALOG_QWEN_AUDIO_TTS_3_1,
            "default": DEFAULT_QWEN_SPEAKER
        });
        let next_norm = normalize_voice_library(Some(&next_scheme_raw), "audio").unwrap();
        assert_eq!(next_norm["enabled"], json!(false));
        assert_eq!(next_norm["catalog"], json!(CATALOG_QWEN_AUDIO_TTS_3_1));

        // 校验千问 3.1 内嵌 8 条官方试听且预拼接零拷贝 JSON 完整
        let qwen_voices = parsed_catalog(CATALOG_QWEN_AUDIO_TTS_3_1);
        let with_trial = qwen_voices
            .iter()
            .filter(|v| {
                v.get("trial_url")
                    .and_then(Value::as_str)
                    .is_some_and(|s| s.starts_with("https://"))
            })
            .count();
        assert_eq!(with_trial, 8);
        assert_eq!(qwen_voices.len(), 11);
        assert!(parsed_catalog(CATALOG_DOUBAO_TTS_2).len() > 200);
        assert_eq!(parsed_catalog(CATALOG_DOUBAO_TTS_3).len(), 69);
    }

    #[test]
    fn doubao_tts_3_catalog_loads_69_unique_voices_and_filters_legacy() {
        let voices = parsed_catalog(CATALOG_DOUBAO_TTS_3);
        assert_eq!(voices.len(), 69);
        let mut ids = HashSet::new();
        for v in voices.iter() {
            let id = v.get("id").and_then(|x| x.as_str()).expect("voice id");
            assert!(is_valid_tts_3_speaker(id), "invalid 3.0 voice id: {id}");
            assert!(ids.insert(id), "duplicate 3.0 voice id: {id}");
            assert!(
                v.get("avatar")
                    .and_then(|x| x.as_str())
                    .is_some_and(|s| s.starts_with("https://")),
                "missing 3.0 avatar for {id}"
            );
            assert!(
                v.get("trial_url")
                    .and_then(|x| x.as_str())
                    .is_some_and(|s| s.starts_with("https://")),
                "missing 3.0 trial_url for {id}"
            );
        }
        assert!(ids.contains(DEFAULT_TTS_3_SPEAKER));
        assert!(ids.contains("multi_male_motivational-coach_v3_uranus_bigtts"));
        assert!(ids.contains("multi_male_michael-mouse_v3_uranus_bigtts"));
        assert!(ids.contains("multi_female_sichuandialectfemalevoicedb_3_v3_uranus_bigtts"));

        // 拒绝 1.0/2.0 旧音色，允许 3.0 音色与自定义复刻音色
        assert!(!is_valid_tts_3_speaker("zh_female_vv_uranus_bigtts"));
        assert!(!is_valid_tts_3_speaker("saturn_zh_female_cancan_tob"));
        assert!(is_valid_tts_3_speaker("S_custom_clone_v3"));

        let raw = json!({
            "enabled": true,
            "catalog": CATALOG_DOUBAO_TTS_3,
            "default": "zh_female_vv_uranus_bigtts",
            "custom": [
                { "id": "S_custom_clone_v3", "name": "自定义 3.0" },
                { "id": "zh_female_vv_uranus_bigtts", "name": "2.0 旧音色应过滤" }
            ]
        });
        let norm = normalize_voice_library(Some(&raw), "audio").unwrap();
        assert_eq!(norm["catalog"], json!(CATALOG_DOUBAO_TTS_3));
        assert_eq!(norm["default"], json!(DEFAULT_TTS_3_SPEAKER));
        let custom = norm["custom"].as_array().unwrap();
        assert_eq!(custom.len(), 1);
        assert_eq!(custom[0]["id"], json!("S_custom_clone_v3"));
    }
}

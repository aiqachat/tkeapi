/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use serde::Deserialize;

/// 阶梯 enabled 缺省视为启用（与前端 Switch / RateDisplay 语义一致）
pub fn default_tier_enabled() -> bool {
    true
}

/// 供解析分辨率费率使用的辅助结构体
#[derive(Debug, Clone, Deserialize)]
pub struct ResolutionTier {
    pub resolution: String,
    pub rate: f64,
    #[serde(default = "default_tier_enabled")]
    pub enabled: bool,
    /// 图片：有图（图生图）倍率，仅 image_resolution 使用
    #[serde(default)]
    pub image_ref_multiplier: Option<f64>,
    /// 图片输入单价，仅 image_resolution_io 使用
    #[serde(default)]
    pub input_rate: f64,
    /// 无参考视频：生成秒单价，仅 video_seconds_ref 区分参考视频时使用
    #[serde(default)]
    pub rate_no_ref: Option<f64>,
    /// 有参考视频：生成秒单价，仅 video_seconds_ref 区分参考视频时使用
    #[serde(default)]
    pub rate_ref: Option<f64>,
    /// 有参考视频：输入秒单价，仅 video_seconds_ref 区分参考视频时使用
    #[serde(default)]
    pub input_rate_ref: Option<f64>,
}

/// 供视频画质（分辨率及帧率阶梯）计费使用的辅助结构体
#[derive(Debug, Clone, Deserialize)]
pub struct VideoQualityTier {
    pub resolution: String,
    pub fps_range: String,
    pub rate: f64,
    #[serde(default = "default_tier_enabled")]
    pub enabled: bool,
}

/// 供按分辨率像素计费使用的辅助结构体
#[derive(Debug, Clone, Deserialize)]
pub struct SizeTier {
    pub size: String,
    #[serde(default)]
    pub rate: f64,
    #[serde(default = "default_tier_enabled")]
    pub enabled: bool,
    /// 有图（图生图）倍率
    #[serde(default)]
    pub image_ref_multiplier: Option<f64>,
    /// 是否启用画质独立定价
    #[serde(default)]
    pub quality_pricing: bool,
    /// 低画质单价（quality_pricing 开启时生效）
    #[serde(default)]
    pub rate_low: Option<f64>,
    /// 中画质单价（quality_pricing 开启时生效）
    #[serde(default)]
    pub rate_medium: Option<f64>,
    /// 高画质单价（quality_pricing 开启时生效）
    #[serde(default)]
    pub rate_high: Option<f64>,
}

/// 供火山 Seedream Pro 输出像素档阶梯计费使用的辅助结构体
#[derive(Debug, Clone, Deserialize)]
pub struct VolcSeedreamTier {
    pub max_pixels_wan: f64,
    pub rate: f64,
    #[serde(default)]
    pub layer_rate: Option<f64>,
    #[serde(default = "default_tier_enabled")]
    pub enabled: bool,
}

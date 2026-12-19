/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use serde::{Deserialize, Serialize};

/// 站点基本信息设置
#[derive(Debug, Serialize, Deserialize, Clone, Default)]
pub struct SiteSettings {
    #[serde(default = "default_site_name")]
    pub name: String,
    #[serde(default = "default_site_name")]
    pub title: String,
    /// 站点简介，用于系统定位与管理后台悬停提示
    #[serde(default)]
    pub intro: String,
    #[serde(default)]
    pub keywords: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub favicon: String,
    #[serde(default)]
    pub logo: String,
    /// 控制台 Logo/站点名点击跳转地址（留空则不可点击）
    #[serde(default)]
    pub logo_title_url: String,
    #[serde(default)]
    pub login_title: String,
    /// 登录页标题点击跳转地址（留空则回退到 logo_title_url，仍空则不可点击）
    #[serde(default)]
    pub login_title_url: String,
    #[serde(default)]
    pub login_subtitle: String,
    #[serde(default = "default_enable_multilingual")]
    pub enable_multilingual: bool,
    /// 站点支持的语言列表（语言代码），如 ["zh", "en"]
    #[serde(default = "default_supported_languages")]
    pub supported_languages: Vec<String>,
    /// 站点默认语言
    #[serde(default = "default_language")]
    pub default_language: String,
    /// 站点运营时区：计费时段、额度刷新、仪表盘/财务自然日等业务切日
    #[serde(default = "default_site_timezone")]
    pub default_timezone: String,
    /// 管理后台展示时区；空则回退站点运营时区
    #[serde(default)]
    pub admin_display_timezone: String,
    /// 是否在前端显示时区后缀
    #[serde(default = "default_show_timezone")]
    pub show_timezone: bool,
    /// 是否允许用户切换亮色/暗色主题（关闭后用户端不显示切换按钮）
    #[serde(default = "default_true_theme")]
    pub enable_theme_toggle: bool,
    /// 站点默认主题："dark" 或 "light"
    #[serde(default = "default_theme_mode")]
    pub default_theme: String,
    /// 网站 ICP 备案号
    #[serde(default)]
    pub icp_number: String,
    /// 公司或运营主体名称
    #[serde(default)]
    pub company_name: String,
    /// 联系邮箱
    #[serde(default)]
    pub contact_email: String,
    /// 联系电话
    #[serde(default)]
    pub contact_phone: String,
    /// 微信联系方式
    #[serde(default)]
    pub contact_wechat: String,
    /// 企业微信联系方式
    #[serde(default)]
    pub contact_wecom: String,
    /// QQ 联系方式
    #[serde(default)]
    pub contact_qq: String,
    /// 钉钉联系方式
    #[serde(default)]
    pub contact_dingtalk: String,
    /// 飞书 / Lark 联系方式
    #[serde(default)]
    pub contact_feishu: String,
    /// Telegram 联系方式
    #[serde(default)]
    pub contact_telegram: String,
    /// WhatsApp 联系方式
    #[serde(default)]
    pub contact_whatsapp: String,
    /// Discord 联系方式
    #[serde(default)]
    pub contact_discord: String,
    /// Line 联系方式
    #[serde(default)]
    pub contact_line: String,
    /// Skype 联系方式
    #[serde(default)]
    pub contact_skype: String,
    /// 站点统计 JS 代码
    #[serde(default)]
    pub analytics_js: String,
    /// 版权信息，显示在登录页面底部
    #[serde(default = "default_copyright")]
    pub copyright: String,
    /// 管理后台访问路径，默认 admin1688
    #[serde(default = "default_admin_path")]
    pub admin_path: String,
    /// 登录页风格："split"（左右风格）或 "classic"（经典风格）
    #[serde(default = "default_login_style")]
    pub login_style: String,
    /// 左右风格下的左侧广告语名言
    #[serde(default)]
    pub login_quote: String,
    /// 是否开启注册 IP 黑名单拦截
    #[serde(default)]
    pub ip_blacklist_enabled: bool,
    /// 注册 IP 黑名单列表 (支持单 IP 及 CIDR 网段)
    #[serde(default)]
    pub ip_blacklist: Vec<String>,
    /// 是否开启注册 IP 白名单。命中后不受黑名单与当日注册次数限制
    #[serde(default = "default_true")]
    pub ip_whitelist_enabled: bool,
    /// 注册 IP 白名单。默认放行 10.0.0.0/24、192.168.1.0/24、172.16.0.0/24、127.0.0.0/24
    #[serde(default = "default_registration_ip_whitelist")]
    pub ip_whitelist: Vec<String>,
    /// 站点运营模式："normal"（常规运营模式）| "card_pool"（卡池模式：关闭用户端展示与登录，仅允许后台代入用户创建/查看令牌）
    #[serde(default = "default_site_mode")]
    pub site_mode: String,
    /// 常规运营模式下的站点运行状态开关：false = 正常运行，true = 关站维护（禁注册/找回/改密/充值/建令牌/改令牌）
    #[serde(default)]
    pub site_maintenance: bool,
}

pub const SITE_MODE_NORMAL: &str = "normal";
pub const SITE_MODE_CARD_POOL: &str = "card_pool";

fn default_site_mode() -> String {
    SITE_MODE_NORMAL.to_string()
}

pub fn default_registration_ip_whitelist() -> Vec<String> {
    vec![
        "10.0.0.0/24".to_string(),
        "192.168.1.0/24".to_string(),
        "172.16.0.0/24".to_string(),
        "127.0.0.0/24".to_string(),
    ]
}

fn default_login_style() -> String {
    "split".to_string()
}

fn default_admin_path() -> String {
    "admin1688".to_string()
}

fn default_copyright() -> String {
    "© 2026 TkeAPI. All rights reserved.".to_string()
}

fn default_site_name() -> String {
    "Tkeapi".to_string()
}

fn default_true_theme() -> bool {
    true
}

fn default_theme_mode() -> String {
    "dark".to_string()
}

fn default_enable_multilingual() -> bool {
    true
}

fn default_supported_languages() -> Vec<String> {
    vec!["zh".to_string(), "en".to_string()]
}

fn default_language() -> String {
    "zh".to_string()
}

fn default_site_timezone() -> String {
    // timedisplay 默认 UTC+8；不可用 iana_time_zone：进程已锁定 TZ=UTC，会把站点运营时区误判成 UTC。
    crate::time_system::DEFAULT_TIMEDISPLAY.to_string()
}

impl SiteSettings {
    /// 管理后台展示时区；未配置或非法时回退站点运营时区。
    pub fn resolved_admin_display_timezone(&self) -> String {
        crate::time_system::resolve_admin_display_name(
            &self.admin_display_timezone,
            &self.default_timezone,
        )
    }

    /// 归一化站点运营模式（未配置或非法值均安全回落为常规运营模式）
    pub fn resolved_site_mode(&self) -> &'static str {
        if self.site_mode.trim().eq_ignore_ascii_case(SITE_MODE_CARD_POOL) {
            SITE_MODE_CARD_POOL
        } else {
            SITE_MODE_NORMAL
        }
    }

    /// 是否处于卡池模式（用户端完全关闭展示与登录，仅支持管理后台代入普通用户创建/查看令牌）
    pub fn is_card_pool_mode(&self) -> bool {
        self.resolved_site_mode() == SITE_MODE_CARD_POOL
    }

    /// 是否处于常规运营模式下的关站维护状态（切至卡池模式时运行时自动忽略此开关）
    pub fn is_maintenance_mode(&self) -> bool {
        !self.is_card_pool_mode() && self.site_maintenance
    }
}

fn default_show_timezone() -> bool {
    true
}

pub const DEFAULT_TOS_ZH: &str = r#"<h2>服务条款 (Terms of Service)</h2>
<p>欢迎使用本平台服务。本服务条款（以下简称“本条款”）是由用户（以下简称“您”）与本平台运营方就本平台提供的各项服务所订立的具有法律约束力的协议。在注册、登录或使用本平台服务之前，请您务必认真阅读并充分理解本条款的全部内容。当您使用本平台提供的任何服务时，即表示您已阅读、理解并同意接受本条款的全部约束。</p>

<h3>一、服务内容与范围</h3>
<p>1. 本平台致力于为开发者与企业提供一站式人工智能（AI）接口中继分发、网关调度、API 令牌管理、在线创作（Playground）以及相关配套工具与技术支持服务。</p>
<p>2. 平台支持多模型统一接入与智能路由，包括但不限于大语言模型（LLM）、图像生成、视频生成、语音合成及自定义工作流接口。</p>
<p>3. 平台有权根据业务发展、技术升级或政策变化，对现有服务内容进行调整、升级、暂停或终止，并在合理时间内通过站内公告或系统消息予以通知。</p>

<h3>二、账户注册与安全规范</h3>
<p>1. 您在注册账户时应提供真实、准确、有效的注册信息（如邮箱地址），并对账户信息的真实性负责。</p>
<p>2. 您应妥善保管自己的账户凭据及在平台内创建的所有 API 令牌（API Keys / Access Tokens）。您对利用该账户或 API 令牌所进行的一切调用、操作及产生的所有结果承担完全责任。</p>
<p>3. 若您发现任何未经授权使用账户或 API 令牌的安全漏洞，应立即通知平台管理员并及时在控制台重置或删除相关令牌。</p>

<h3>三、服务使用规范与合规承诺</h3>
<p>1. 您承诺严格遵守所在国家或地区适用的法律法规、行业规范及公共道德准则，不得利用本平台从事任何违法、侵权、有害或危害网络安全的活动。</p>
<p>2. <strong>严禁行为包括但不限于：</strong></p>
<ul>
  <li>输入、生成或传播含有违法违规、暴力恐吓、淫秽色情、虚假谣言、侵犯他人隐私或知识产权的内容；</li>
  <li>对平台基础设施或上游接口实施恶意扫描、逆向工程、DDoS 攻击、高频恶意刷量等破坏系统稳定性的行为；</li>
  <li>绕过平台的额度限制、并发限制或安全风控策略；</li>
  <li>转售、滥用未经授权的系统资源或从事侵犯第三方合法权益的行为。</li>
</ul>
<p>3. 如用户违反上述规定，平台有权不经事先通知即采取限制调用速率、冻结 API 令牌、扣减违规所得、暂停或永久封禁账户等措施，并保留依法追究法律责任的权利。</p>

<h3>四、计费、充值与消费规则</h3>
<p>1. 本平台服务采用基于实际调用量（如 Token 数、请求次数、计算时长等）的计费模式，具体费率以平台各模型和服务的实时定价规则为准。</p>
<p>2. 您可通过平台支持的在线充值方式或兑换码（Redemption Code）为账户充值。充值金额将计入您的账户可用余额。</p>
<p>3. 除法律法规另有强制性规定或平台明确约定的特殊情形外，账户充值与兑换码一旦核销成功即视为消费履行，原则上不支持退款、提现或转让。</p>

<h3>五、免责声明与服务限制</h3>
<p>1. <strong>第三方模型输出免责：</strong> 本平台作为技术中继与调度网关，所接入的各 AI 模型由独立第三方提供商运行。平台不对任何模型生成内容的真实性、准确性、完整性、合法性或特定用途适用性作任何明示或暗示的保证。生成内容仅供参考，不代表平台立场。</p>
<p>2. <strong>服务可用性保障：</strong> 平台将尽合理商业努力保障系统的高可用性与稳定性。但对于因上游服务商接口波动、网络故障、设备维护、不可抗力等非平台可控原因造成的服务中断、延迟或数据异常，平台不承担违约及赔偿责任。</p>

<h3>六、协议修改与解释权</h3>
<p>平台保留随时修改本服务条款的权利。修改后的条款一旦公布即生效。若您在条款修改后继续使用本服务，即视为您已接受修改后的条款。本条款的最终解释权归平台所有。</p>"#;

pub const DEFAULT_PRIVACY_ZH: &str = r#"<h2>隐私协议 (Privacy Policy)</h2>
<p>本平台非常重视用户的个人信息与隐私安全。本隐私协议（以下简称“本协议”）详细阐述了在您注册、登录、调用 API 及使用本平台各项功能时，我们如何收集、使用、存储、保护及处理您的个人信息和数据。请您在使用我们的服务前仔细阅读并确认已充分理解本协议。</p>

<h3>一、我们收集的信息</h3>
<p>为了向您提供稳定、安全的人工智能 API 中继与管理服务，我们仅收集实现业务功能所必需的最少信息：</p>
<ul>
  <li><strong>账户与身份信息：</strong> 注册及登录时提供的用户名、电子邮箱地址、认证凭据或经您授权的第三方登录信息（如 GitHub、Google、微信等授权标识）。</li>
  <li><strong>API 令牌与配置：</strong> 您在控制台创建的 API 令牌（API Keys）、调用权限配置、自定义模型分组、IP 白名单及限流策略。</li>
  <li><strong>调用与日志数据：</strong> 为保障服务调用链路追踪、计费结算及安全审计，系统会自动记录 API 请求时间戳、调用的模型名称、请求与响应消耗的 Token 数量/额度、客户端 IP 地址、HTTP 状态码及响应耗时。</li>
  <li><strong>交易与资产信息：</strong> 账户余额充值记录、订单流水、兑换码核销记录、消费明细以及您在创作中心或素材库中主动上传和保存的资源。</li>
</ul>

<h3>二、信息的使用目的</h3>
<p>我们收集的信息将严格用于以下用途：</p>
<ol>
  <li><strong>提供与执行服务：</strong> 完成 API 请求的身份鉴权、实时中继转发、响应流推送及创作工具交互；</li>
  <li><strong>计费与账单核算：</strong> 准确计算每次调用的 Token 消耗与费用扣除，维护账户余额真实准确；</li>
  <li><strong>安全防护与防滥用：</strong> 识别异常高频调用、恶意刷量、未授权访问等安全威胁，执行速率限制与风控策略；</li>
  <li><strong>系统运维与优化：</strong> 分析接口调用性能、可用性指标，排查系统故障并改进产品体验；</li>
  <li><strong>客户服务与合规：</strong> 处理您的技术支持工单，并在符合法律法规要求的前提下配合监管部门的必要安全审计。</li>
</ol>

<h3>三、Prompt 与生成内容的数据隐私</h3>
<p>1. 您通过 API 接口或创作中心（Playground）提交的 Prompt（提示词）、上下文文本、图片或音频数据，仅用于实时转发给您所选定的上游 AI 模型供应商进行推理处理。</p>
<p>2. 本平台<strong>不会</strong>将您的提示词和业务内容出售给任何第三方，亦不会将您的私有业务数据用于未经许可的模型训练或商业挖掘。</p>
<p>3. 系统仅在必要范围内对请求进行安全合规过滤或为调试排错提供短期技术日志，日志在保存周期结束后将自动清理。</p>

<h3>四、信息的共享、转让与披露</h3>
<p>1. <strong>必要服务共享：</strong> 为完成您发起的 AI 调用请求，您的请求数据将传输给对应的上游第三方模型提供商（如 OpenAI、Anthropic、Google、智谱、阿里云等）。该等提供商将依据其各自的隐私政策和数据保护协议处理请求。</p>
<p>2. 除上述必要服务履行、获得您的明确同意，或根据法律法规、司法裁决、政府监管机构的法定强制要求外，我们不会向任何无关第三方共享、出售或披露您的个人信息。</p>

<h3>五、数据安全与保护措施</h3>
<p>1. 我们采用行业标准的安全技术措施（如 HTTPS/TLS 全链路传输加密、数据库敏感字段哈希存储、多层防火墙与访问隔离机制）保护您的数据免受未经授权的访问、泄露、篡改或损毁。</p>
<p>2. 用户的密码均经过强加密哈希算法（如 bcrypt/argon2）存储，系统管理员亦无法明文查看您的密码。</p>

<h3>六、您的权利与联系我们</h3>
<p>1. 您有权随时在管理面板中查看、修改您的个人资料，随时生成、禁用或删除您的 API 令牌，以及导出调用明细与账单记录。</p>
<p>2. 如果您对本隐私协议有任何疑问、意见或希望申请注销账户及删除关联数据，请通过平台官方工单系统或管理员联络渠道与我们取得联系。</p>"#;

pub const DEFAULT_TOS_EN: &str = r#"<h2>Terms of Service</h2>
<p>Welcome to our platform. These Terms of Service ("Terms") constitute a legally binding agreement between you ("User", "you") and the operator of this platform ("we", "us", "our"). By registering, accessing, calling our APIs, or otherwise using any services provided by this platform, you acknowledge that you have read, understood, and agreed to be bound by all terms and conditions set forth herein.</p>

<h3>1. Services Provided</h3>
<p>1.1. Our platform provides unified Artificial Intelligence (AI) API relay, intelligent dispatching, API token management, online creative playground, asset management, and related technical infrastructure services.</p>
<p>1.2. The platform aggregates multiple upstream AI models, including Large Language Models (LLMs), image generation, video generation, voice synthesis, and custom workflow relays.</p>
<p>1.3. We reserve the right to modify, upgrade, suspend, or discontinue any feature of the services at our discretion, with reasonable prior notice provided through the platform where feasible.</p>

<h3>2. Account Registration and Security</h3>
<p>2.1. You must provide accurate, current, and complete information during registration and maintain the confidentiality of your account credentials.</p>
<p>2.2. You are solely responsible for all actions, API invocations, and billing incurred under your account and associated API Keys (Access Tokens), whether authorized by you or not.</p>
<p>2.3. If you suspect any compromise, leakage, or unauthorized use of your credentials or API keys, you must immediately revoke or reset the affected keys via the dashboard and notify platform administrators.</p>

<h3>3. Acceptable Use Policy</h3>
<p>3.1. You agree to comply with all applicable local, national, and international laws, regulations, and industry standards when using our services.</p>
<p>3.2. <strong>Prohibited activities include, but are not limited to:</strong></p>
<ul>
  <li>Submitting, generating, or distributing unlawful, violent, sexually explicit, defamatory, fraudulent, or infringing content;</li>
  <li>Conducting cyber attacks, unauthorized vulnerability scanning, reverse engineering, DDoS attacks, or excessive abusive scraping against our infrastructure or upstream providers;</li>
  <li>Circumventing platform rate limits, quota controls, or security monitoring mechanisms;</li>
  <li>Reselling, sublicensing, or exploiting platform resources without explicit written authorization.</li>
</ul>
<p>3.3. Any breach of this policy may result in immediate rate throttling, API key suspension, balance forfeiture, or permanent account termination without prior notice, along with potential legal action.</p>

<h3>4. Billing, Pricing and Payments</h3>
<p>4.1. Usage is billed based on real-time consumption (e.g., token count, request volume, or compute duration) in accordance with the current pricing schedule published on the platform.</p>
<p>4.2. You may add funds to your account balance via supported payment methods or redeem authorized coupon/redemption codes.</p>
<p>4.3. All purchases, balance top-ups, and coupon redemptions are final and non-refundable once credited, except where mandatory applicable law provides otherwise.</p>

<h3>5. Disclaimers and Limitation of Liability</h3>
<p>5.1. <strong>Third-Party Model Outputs:</strong> The platform acts as a technology gateway and proxy. AI model outputs are generated dynamically by third-party upstream providers. We make no warranties, express or implied, regarding the accuracy, completeness, validity, or fitness for a particular purpose of any generated content.</p>
<p>5.2. <strong>Service Availability:</strong> While we strive for high availability and low latency, we do not guarantee uninterrupted or error-free service. We are not liable for upstream service disruptions, latency spikes, force majeure events, or downstream indirect losses.</p>

<h3>6. Amendments and Governing Law</h3>
<p>We reserve the right to revise these Terms at any time. Continued use of the platform following the posting of updated Terms constitutes your binding acceptance of the revised Terms.</p>"#;

pub const DEFAULT_PRIVACY_EN: &str = r#"<h2>Privacy Policy</h2>
<p>We are committed to safeguarding your privacy and personal data. This Privacy Policy explains how we collect, use, process, disclose, and protect your information when you access our platform, register an account, utilize our APIs, or interact with our services. Please review this policy carefully.</p>

<h3>1. Information We Collect</h3>
<p>We collect only the minimum necessary data required to deliver reliable and secure AI API relay services:</p>
<ul>
  <li><strong>Account & Profile Data:</strong> Username, email address, authentication credentials, or authorization identifiers from third-party OAuth providers (e.g., GitHub, Google, WeChat).</li>
  <li><strong>API Keys & Configurations:</strong> API tokens created in your dashboard, permission scopes, model routing rules, IP whitelists, and rate limit settings.</li>
  <li><strong>Usage & Operational Logs:</strong> Request timestamps, requested model names, token consumption metrics, client IP addresses, HTTP status codes, and request durations for billing and auditing purposes.</li>
  <li><strong>Billing & Assets:</strong> Top-up order history, balance ledgers, redemption code records, and files or assets uploaded in your creative workspace.</li>
</ul>

<h3>2. How We Use Your Information</h3>
<p>Your information is used strictly for the following purposes:</p>
<ol>
  <li><strong>Service Delivery:</strong> Authenticating API requests, performing real-time request routing, streaming responses, and managing platform features;</li>
  <li><strong>Billing & Account Management:</strong> Calculating real-time token and credit consumption to maintain accurate ledger balances;</li>
  <li><strong>Security & Abuse Prevention:</strong> Detecting fraudulent calls, enforcing rate limits, mitigating malicious traffic, and ensuring platform integrity;</li>
  <li><strong>Infrastructure Optimization:</strong> Monitoring system reliability, debugging performance bottlenecks, and improving user experience;</li>
  <li><strong>Compliance & Support:</strong> Responding to support inquiries and complying with statutory audit and legal retention requirements.</li>
</ol>

<h3>3. Data Privacy of Prompts & Generated Content</h3>
<p>3.1. Prompts, messages, images, and other inputs submitted through our APIs or playground are transmitted in real time to the selected upstream AI model providers solely for inference execution.</p>
<p>3.2. We do <strong>NOT</strong> sell your prompts or proprietary business data to third parties, nor do we use your private data for unconsented model training.</p>
<p>3.3. Technical logs are retained only for the duration necessary for audit, debugging, and billing validation, after which they are systematically purged.</p>

<h3>4. Data Sharing & Third-Party Providers</h3>
<p>4.1. <strong>Upstream AI Providers:</strong> In order to fulfill your API requests, necessary payload data is forwarded to the designated upstream providers (such as OpenAI, Anthropic, Google, Zhipu, Alibaba Cloud, etc.), who process data in accordance with their respective privacy policies.</p>
<p>4.2. We do not sell, rent, or trade your personal data to third parties. We disclose data only when legally required by judicial or regulatory authorities.</p>

<h3>5. Data Security Measures</h3>
<p>We implement robust technical and organizational security measures, including end-to-end TLS/HTTPS encryption, strong cryptographic password hashing (e.g., bcrypt/argon2), and strict role-based access controls to prevent unauthorized access, alteration, or disclosure of your data.</p>

<h3>6. Your Rights and Contact</h3>
<p>You have the right to access, update, or revoke your API keys and profile information at any time via the console. If you have questions regarding this Privacy Policy or wish to request account deletion, please contact platform support.</p>"#;

/// 站点协议设置
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct AgreementSettings {
    #[serde(default = "default_agreement_mode")]
    pub tos_mode: String, // "text" or "link"
    #[serde(default = "default_agreement_mode")]
    pub tos_mode_en: String,
    #[serde(default = "default_tos_content_zh")]
    pub tos_content: String,
    #[serde(default = "default_tos_content_en")]
    pub tos_content_en: String,
    #[serde(default)]
    pub tos_link: String,
    #[serde(default)]
    pub tos_link_en: String,
    #[serde(default = "default_agreement_mode")]
    pub privacy_mode: String, // "text" or "link"
    #[serde(default = "default_agreement_mode")]
    pub privacy_mode_en: String,
    #[serde(default = "default_privacy_content_zh")]
    pub privacy_content: String,
    #[serde(default = "default_privacy_content_en")]
    pub privacy_content_en: String,
    #[serde(default)]
    pub privacy_link: String,
    #[serde(default)]
    pub privacy_link_en: String,
    #[serde(default = "default_true")]
    pub tos_enabled: bool,
    #[serde(default = "default_true")]
    pub privacy_enabled: bool,
}

impl Default for AgreementSettings {
    fn default() -> Self {
        Self {
            tos_mode: default_agreement_mode(),
            tos_mode_en: default_agreement_mode(),
            tos_content: default_tos_content_zh(),
            tos_content_en: default_tos_content_en(),
            tos_link: String::new(),
            tos_link_en: String::new(),
            privacy_mode: default_agreement_mode(),
            privacy_mode_en: default_agreement_mode(),
            privacy_content: default_privacy_content_zh(),
            privacy_content_en: default_privacy_content_en(),
            privacy_link: String::new(),
            privacy_link_en: String::new(),
            tos_enabled: true,
            privacy_enabled: true,
        }
    }
}

fn default_agreement_mode() -> String {
    "text".to_string()
}

fn default_tos_content_zh() -> String {
    DEFAULT_TOS_ZH.to_string()
}

fn default_tos_content_en() -> String {
    DEFAULT_TOS_EN.to_string()
}

fn default_privacy_content_zh() -> String {
    DEFAULT_PRIVACY_ZH.to_string()
}

fn default_privacy_content_en() -> String {
    DEFAULT_PRIVACY_EN.to_string()
}

/// 辅助货币设置
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct AuxiliaryCurrency {
    #[serde(default)]
    pub code: String, // e.g., "USD"
    #[serde(default)]
    pub symbol: String, // e.g., "$"
    #[serde(default)]
    pub exchange_rate: f64, // e.g., if default is CNY and this is USD, rate could be 0.14
    #[serde(default = "default_true")]
    pub enabled: bool,
}

/// 单币种汇率配置。汇率口径：1 默认货币 = 该币种的汇率
#[derive(Debug, Serialize, Deserialize, Clone, Default)]
pub struct FxCurrencyConfig {
    #[serde(default)]
    pub code: String,
    /// 单币种手动：开启后该币种固定使用 manual_rate，不跟随自动汇率。
    /// `adjust = "manual"` 时与此同时为 true；旧数据只有该字段。
    #[serde(default)]
    pub manual: bool,
    #[serde(default)]
    pub manual_rate: f64,
    /// 空：跟随实时汇率（旧的整站 `markup_percent` 仍加在收款汇率上）。
    /// `percent`：实时汇率 × adjust_value%。100 为在线汇率，110 为 1.1 倍，50 为一半。
    /// `amount`：实时汇率 + adjust_value。
    /// `manual`：使用 manual_rate，不再叠加整站加价。
    #[serde(default)]
    pub adjust: String,
    #[serde(default)]
    pub adjust_value: f64,
    /// 是否作为辅助货币在模型广场、模型列表等页面展示
    #[serde(default = "default_true")]
    pub display: bool,
}

/// 汇率设置：auto 按免费汇率源定时刷新；manual 全部使用手动汇率。
/// `live_enabled` 默认关闭：国内单币种不请求外部汇率，只按默认货币收款。
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct FxSettings {
    /// 实时汇率总开关。关闭后不拉取汇率，跨币种渠道不可收款。
    #[serde(default)]
    pub live_enabled: bool,
    #[serde(default = "default_fx_mode")]
    pub mode: String,
    #[serde(default = "default_fx_refresh_interval_minutes")]
    pub refresh_interval_minutes: u32,
    /// 旧版整站加价。币种未单独配置 `adjust` 时仍加在收款汇率上；
    /// 新配置把加价写进各币种后此处为 0。
    #[serde(default)]
    pub markup_percent: f64,
    /// 自动汇率超过该小时数未更新时停止跨币种收款
    #[serde(default = "default_fx_max_stale_hours")]
    pub max_stale_hours: u32,
    /// 手动汇率保存时的默认货币；与当前默认货币不一致时手动汇率作废
    #[serde(default)]
    pub manual_base: String,
    #[serde(default)]
    pub currencies: Vec<FxCurrencyConfig>,
}

fn default_fx_mode() -> String {
    "auto".to_string()
}

fn default_fx_refresh_interval_minutes() -> u32 {
    60
}

fn default_fx_max_stale_hours() -> u32 {
    48
}

impl Default for FxSettings {
    fn default() -> Self {
        Self {
            live_enabled: false,
            mode: default_fx_mode(),
            refresh_interval_minutes: default_fx_refresh_interval_minutes(),
            markup_percent: 0.0,
            max_stale_hours: default_fx_max_stale_hours(),
            manual_base: String::new(),
            currencies: Vec::new(),
        }
    }
}

/// 货币设置
#[derive(Debug, Serialize, Deserialize, Clone, Default)]
pub struct CurrencySettings {
    #[serde(default)]
    pub default_currency: String,
    #[serde(default)]
    pub currency_symbol: String,
    #[serde(default)]
    pub currency_unit: String,
    #[serde(default)]
    pub token_ratio: f64,
    /// 对外由 `fx` 与实时汇率推导；库内仅残留旧版手填值，读取时作为汇率初始值
    #[serde(default)]
    pub auxiliary_currencies: Vec<AuxiliaryCurrency>,
    #[serde(default)]
    pub fx: FxSettings,
    #[serde(default = "default_quick_amounts")]
    pub quick_amounts: Vec<f64>,
    /// 是否允许用户钱包充值时输入自定义金额；关闭后后端强校验金额必须命中 quick_amounts 预设档位（防外部零散标价借壳拉码）
    #[serde(default = "default_true")]
    pub allow_custom_recharge_amount: bool,
    #[serde(default = "default_min_recharge_amount")]
    pub min_recharge_amount: f64,
    #[serde(default = "default_max_recharge_amount")]
    pub max_recharge_amount: f64,
}

fn default_quick_amounts() -> Vec<f64> {
    vec![20.0, 50.0, 100.0, 500.0, 1000.0, 5000.0]
}

fn default_min_recharge_amount() -> f64 {
    5.0
}

fn default_max_recharge_amount() -> f64 {
    10000.0
}

/// 登录方式设置 — 控制用户端与管理端登录及两步验证策略
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct LoginSettings {
    #[serde(default = "default_true")]
    pub enable_username_login: bool,
    #[serde(default)]
    pub enable_mobile_login: bool,
    #[serde(default)]
    pub enable_email_login: bool,
    #[serde(default)]
    pub enable_wechat_login: bool,
    #[serde(default)]
    pub enable_google_login: bool,
    /// 允许用户通过手机号验证码找回密码
    #[serde(default)]
    pub enable_mobile_password_recovery: bool,
    /// 允许用户通过邮箱验证码找回密码
    #[serde(default)]
    pub enable_email_password_recovery: bool,
    /// 允许用户通过已绑定的两步验证（2FA / TOTP）找回密码（需同时启用 `enable_totp` 才生效）
    #[serde(default)]
    pub enable_totp_password_recovery: bool,
    /// 是否允许用户开启并使用两步验证（2FA / TOTP）
    #[serde(default)]
    pub enable_totp: bool,
    /// 是否在未绑定 2FA 时向普通用户展示顶部安全提醒横幅（默认 false 不显示；管理员身份始终不展示）
    #[serde(default)]
    pub enable_totp_banner: bool,
    /// 两步验证执行策略模式：silent=自主开启(默认), recommend=安全建议(横幅), enforce=强制管控(触发必绑)
    #[serde(default = "default_totp_policy")]
    pub totp_policy: String,
    /// 触发 2FA 校验的功能节点集合：["login", "change_password", "manage_tokens", "manage_totp"]
    #[serde(default = "default_totp_enforced_actions")]
    pub totp_enforced_actions: Vec<String>,
    /// 是否强制所有管理员启用并使用两步验证（默认 false：已绑管理员强制验 2FA，未绑管理员高危操作降级验登录密码）
    #[serde(default)]
    pub enforce_admin_totp: bool,
    /// 2FA / 高危密码核验通过后的免重复验证时长（分钟，默认 15，范围 0..=1440；0 表示每次均需验证）
    #[serde(default = "default_totp_sudo_minutes")]
    pub totp_sudo_minutes: i64,
}

pub fn default_totp_sudo_minutes() -> i64 {
    15
}

impl Default for LoginSettings {
    fn default() -> Self {
        Self {
            enable_username_login: false,
            enable_mobile_login: false,
            enable_email_login: false,
            enable_wechat_login: false,
            enable_google_login: false,
            enable_mobile_password_recovery: false,
            enable_email_password_recovery: false,
            enable_totp_password_recovery: false,
            enable_totp: false,
            enable_totp_banner: false,
            totp_policy: String::new(),
            totp_enforced_actions: Vec::new(),
            enforce_admin_totp: false,
            totp_sudo_minutes: default_totp_sudo_minutes(),
        }
    }
}

pub fn default_totp_policy() -> String {
    "silent".to_string()
}

pub fn default_totp_enforced_actions() -> Vec<String> {
    vec![
        "login".to_string(),
        "change_password".to_string(),
        "manage_tokens".to_string(),
        "manage_totp".to_string(),
    ]
}

/// 站点实际生效的找回密码通道集合（统一收口新细粒度开关与旧 `registration.enable_password_recovery` 兼容）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct EffectivePasswordRecovery {
    pub mobile: bool,
    pub email: bool,
    pub totp: bool,
}

impl EffectivePasswordRecovery {
    pub fn any_enabled(&self) -> bool {
        self.mobile || self.email || self.totp
    }
}

impl LoginSettings {
    /// 是否已显式开启任意一种细粒度找回密码方式
    pub fn has_explicit_password_recovery(&self) -> bool {
        self.enable_mobile_password_recovery
            || self.enable_email_password_recovery
            || self.enable_totp_password_recovery
    }

    /// 计算当前实际生效的找回密码方式：
    /// - 任一细粒度开关开启时严格按新开关生效（2FA 找回要求用户端 `enable_totp` 同时开启）；
    /// - 仅在存量站点未保存过新开关且旧 `registration.enable_password_recovery == true` 时平滑继承旧行为。
    pub fn effective_password_recovery(
        &self,
        legacy_registration_recovery: bool,
    ) -> EffectivePasswordRecovery {
        if self.has_explicit_password_recovery() {
            EffectivePasswordRecovery {
                mobile: self.enable_mobile_password_recovery,
                email: self.enable_email_password_recovery,
                totp: self.enable_totp && self.enable_totp_password_recovery,
            }
        } else if legacy_registration_recovery {
            EffectivePasswordRecovery {
                mobile: self.enable_mobile_login,
                email: self.enable_email_login || !self.enable_mobile_login,
                totp: false,
            }
        } else {
            EffectivePasswordRecovery::default()
        }
    }

    /// 供管理端读取存量配置时回填继承的旧找回开关（不改写已显式配置的细粒度开关）
    pub fn apply_legacy_password_recovery(&mut self, legacy_registration_recovery: bool) {
        if !self.has_explicit_password_recovery() && legacy_registration_recovery {
            let eff = self.effective_password_recovery(true);
            self.enable_mobile_password_recovery = eff.mobile;
            self.enable_email_password_recovery = eff.email;
        }
    }

    /// 实际生效的高危/取密免验时长（分钟，合法区间 0..=1440）
    pub fn effective_totp_sudo_minutes(&self) -> i64 {
        self.totp_sudo_minutes.clamp(0, 1440)
    }

    /// 实际生效的 2FA 策略模式（平滑兼容历史 enable_totp_banner 字段）
    pub fn resolved_totp_policy(&self) -> &str {
        if self.totp_policy.is_empty() || self.totp_policy == "silent" {
            if self.enable_totp_banner {
                return "recommend";
            }
            return "silent";
        }
        match self.totp_policy.as_str() {
            "recommend" => "recommend",
            "enforce" => "enforce",
            _ => "silent",
        }
    }

    /// 是否处于强制管控模式（触发受控节点必须绑定 2FA）
    pub fn is_totp_enforce_mode(&self) -> bool {
        self.enable_totp && self.resolved_totp_policy() == "enforce"
    }

    /// 是否处于建议模式（未绑定用户在用户端顶部展示横幅）
    #[allow(dead_code)]
    pub fn is_totp_recommend_mode(&self) -> bool {
        self.enable_totp && self.resolved_totp_policy() == "recommend"
    }

    /// 指定业务功能节点是否勾选了 2FA 校验
    pub fn is_totp_action_enforced(&self, action: &str) -> bool {
        if !self.enable_totp {
            return false;
        }
        self.totp_enforced_actions.iter().any(|a| a == action)
    }
}

/// 注册方式设置 — 控制用户端可用的注册方式及安全策略
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct RegistrationSettings {
    #[serde(default)]
    pub enable_username_registration: bool,
    #[serde(default)]
    pub enable_email_registration: bool,
    #[serde(default)]
    pub enable_mobile_registration: bool,
    #[serde(default)]
    pub enable_wechat_registration: bool,
    #[serde(default)]
    pub enable_google_registration: bool,
    #[serde(default)]
    pub enable_password_recovery: bool,
    /// IP 防刷：开启后限制同 IP 每日及周期内注册次数（默认开启）
    #[serde(default = "default_true")]
    pub ip_rate_limit_enabled: bool,
    /// 同 IP 每日最多注册数（默认 3 个）
    #[serde(default = "default_ip_daily_limit")]
    pub ip_daily_limit: i64,
    /// 同 IP 周期限制天数（默认 30 天）
    #[serde(default = "default_ip_window_days")]
    pub ip_window_days: i64,
    /// 同 IP 周期内最多注册数（默认 10 个）
    #[serde(default = "default_ip_window_limit")]
    pub ip_window_limit: i64,
    /// 邮箱防刷：开启后 @ 前仅允许数字+字母+"_"，长度≤25
    #[serde(default)]
    pub email_validation_strict: bool,
    /// 邮箱白名单：开启后仅允许指定域名邮箱注册
    #[serde(default)]
    pub email_whitelist_enabled: bool,
    /// 允许的邮箱域名列表
    #[serde(default = "default_email_whitelist")]
    pub email_whitelist: Vec<String>,
    /// 是否要求绑定手机号（纳入绑定策略）
    #[serde(default)]
    pub require_bind_mobile: bool,
    /// 是否要求绑定邮箱（纳入绑定策略）
    #[serde(default)]
    pub require_bind_email: bool,
    /// 绑定执行方式：all=弹窗必须绑定全部 / any=弹窗必须绑定其一 / prompt_all=仅弹窗提示绑定全部 / prompt_any=仅弹窗提示绑定其一
    /// prompt_only 为旧值，等同 prompt_all
    #[serde(default = "default_bind_enforcement")]
    pub bind_enforcement: String,
    /// 是否开启站点用户实名认证（KYC）
    #[serde(default)]
    pub enable_user_kyc: bool,
    /// 同一真实邮箱最多绑定的用户数，默认 5
    #[serde(default = "default_max_accounts_per_contact")]
    pub max_accounts_per_email: i64,
    /// 同一手机号最多绑定的用户数，默认 5
    #[serde(default = "default_max_accounts_per_contact")]
    pub max_accounts_per_mobile: i64,
    /// 同一微信最多绑定的用户数，默认 5
    #[serde(default = "default_max_accounts_per_contact")]
    pub max_accounts_per_wechat: i64,
    /// 允许国际手机号（E.164）收短信验证码；关闭时只接受中国大陆 11 位号码
    #[serde(default)]
    pub allow_international_mobile: bool,
}

fn default_bind_enforcement() -> String {
    "all".to_string()
}

fn default_max_accounts_per_contact() -> i64 {
    5
}

impl RegistrationSettings {
    /// 是否启用了任一绑定通道
    pub fn bind_policy_active(&self) -> bool {
        self.require_bind_mobile || self.require_bind_email
    }

    pub fn has_valid_mobile(mobile: Option<&str>) -> bool {
        mobile.map(|m| !m.trim().is_empty()).unwrap_or(false)
    }

    pub fn has_valid_email(email: &str) -> bool {
        let email = email.trim();
        !email.is_empty() && !email.to_ascii_lowercase().ends_with("@tokensbyte.local")
    }

    /// 只弹窗，不拦截创建令牌。prompt_only 为旧值，等同 prompt_all
    pub fn is_prompt_enforcement(&self) -> bool {
        matches!(
            self.bind_enforcement.as_str(),
            "prompt_only" | "prompt_all" | "prompt_any"
        )
    }

    /// 勾选项目里绑定一项即满足
    fn requires_any_bind(&self) -> bool {
        matches!(self.bind_enforcement.as_str(), "any" | "prompt_any")
    }

    /// 用户当前绑定是否满足策略（弹窗是否关闭、硬拦截是否放行都用此判断）
    pub fn is_bind_satisfied(&self, email: &str, mobile: Option<&str>) -> bool {
        if !self.bind_policy_active() {
            return true;
        }
        let has_mobile = Self::has_valid_mobile(mobile);
        let has_email = Self::has_valid_email(email);
        match (self.require_bind_mobile, self.require_bind_email) {
            (true, true) => {
                if self.requires_any_bind() {
                    has_mobile || has_email
                } else {
                    has_mobile && has_email
                }
            }
            (true, false) => has_mobile,
            (false, true) => has_email,
            (false, false) => true,
        }
    }

    /// 创建令牌等敏感操作是否应硬拦截
    pub fn should_block_token_create(&self, email: &str, mobile: Option<&str>) -> bool {
        self.bind_policy_active()
            && !self.is_prompt_enforcement()
            && !self.is_bind_satisfied(email, mobile)
    }

    /// 生成创建令牌失败时的提示文案
    pub fn token_bind_block_message(&self) -> String {
        match (self.require_bind_mobile, self.require_bind_email) {
            (true, true) if self.requires_any_bind() => {
                "创建 API 令牌前请先绑定手机号或邮箱".to_string()
            }
            (true, true) => "创建 API 令牌前请先绑定手机号和邮箱".to_string(),
            (true, false) => "创建 API 令牌前请先绑定手机号".to_string(),
            (false, true) => "创建 API 令牌前请先绑定邮箱".to_string(),
            _ => "创建 API 令牌前请先完成账号绑定".to_string(),
        }
    }
}

fn default_true() -> bool {
    true
}

fn is_true(value: &bool) -> bool {
    *value
}

fn default_ip_daily_limit() -> i64 {
    3
}

fn default_ip_window_days() -> i64 {
    30
}

fn default_ip_window_limit() -> i64 {
    10
}

impl Default for RegistrationSettings {
    fn default() -> Self {
        Self {
            enable_username_registration: true,
            enable_email_registration: false,
            enable_mobile_registration: false,
            enable_wechat_registration: false,
            enable_google_registration: false,
            enable_password_recovery: false,
            ip_rate_limit_enabled: true,
            ip_daily_limit: default_ip_daily_limit(),
            ip_window_days: default_ip_window_days(),
            ip_window_limit: default_ip_window_limit(),
            email_validation_strict: false,
            email_whitelist_enabled: false,
            email_whitelist: default_email_whitelist(),
            require_bind_mobile: false,
            require_bind_email: false,
            bind_enforcement: default_bind_enforcement(),
            enable_user_kyc: false,
            max_accounts_per_email: default_max_accounts_per_contact(),
            max_accounts_per_mobile: default_max_accounts_per_contact(),
            max_accounts_per_wechat: default_max_accounts_per_contact(),
            allow_international_mobile: false,
        }
    }
}

fn default_email_whitelist() -> Vec<String> {
    vec![
        "qq.com".to_string(),
        "163.com".to_string(),
        "outlook.com".to_string(),
        "aliyun.com".to_string(),
        "foxmail.com".to_string(),
    ]
}

/// SMTP 邮箱通知设置
#[derive(Debug, Serialize, Deserialize, Clone, Default)]
pub struct SMTPSettings {
    #[serde(default)]
    pub host: String,
    #[serde(default)]
    pub port: u16,
    #[serde(default)]
    pub username: String,
    #[serde(default, deserialize_with = "crate::auth::upstream_crypto::de_decrypt_secret")]
    pub password: String,
    #[serde(default)]
    pub from_address: String,
    #[serde(default)]
    pub from_name: String,
}

/// 单个短信服务商的独立凭证与模板配置
#[derive(Debug, Serialize, Deserialize, Clone, Default, PartialEq, Eq)]
pub struct SmsProviderConfig {
    /// 腾讯云 SecretId / 火山 Access Key
    #[serde(default)]
    pub secret_id: String,
    /// 腾讯云 SecretKey / 火山 Secret Key
    #[serde(default, deserialize_with = "crate::auth::upstream_crypto::de_decrypt_secret")]
    pub secret_key: String,
    /// 腾讯云 SdkAppId / 火山消息组 ID（SmsAccount）
    #[serde(default)]
    pub sdk_app_id: String,
    /// 已审核的短信签名
    #[serde(default)]
    pub sign_name: String,
    /// 验证码模板 ID
    #[serde(default)]
    pub template_id: String,
    /// 余额不足提醒模板 ID（无变量固定正文）
    #[serde(default)]
    pub balance_template_id: String,
    /// 火山验证码模板变量名（TemplateParam JSON 键，默认 code）
    #[serde(default = "default_sms_code_param")]
    pub code_param: String,
}

/// 短信通知设置（provider: tencent | volcengine；缺省 tencent 兼容旧配置）
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct SmsSettings {
    /// 服务商：tencent（腾讯云）| volcengine（火山引擎）
    #[serde(default = "default_sms_provider")]
    pub provider: String,
    /// 腾讯云 SecretId / 火山 Access Key（当前激活服务商的顶层镜像，保持下游消费端零改动）
    #[serde(default)]
    pub secret_id: String,
    /// 腾讯云 SecretKey / 火山 Secret Key
    #[serde(default, deserialize_with = "crate::auth::upstream_crypto::de_decrypt_secret")]
    pub secret_key: String,
    /// 腾讯云 SdkAppId / 火山消息组 ID（SmsAccount）
    #[serde(default)]
    pub sdk_app_id: String,
    /// 已审核的短信签名
    #[serde(default)]
    pub sign_name: String,
    /// 验证码模板 ID
    #[serde(default)]
    pub template_id: String,
    /// 余额不足提醒模板 ID（无变量固定正文）
    #[serde(default)]
    pub balance_template_id: String,
    /// 火山验证码模板变量名（TemplateParam JSON 键，默认 code）
    #[serde(default = "default_sms_code_param")]
    pub code_param: String,
    /// 按服务商标识（tencent / volcengine / 未来扩展）独立持久化各自凭证与模板，切换保存互不覆盖
    #[serde(default)]
    pub providers: std::collections::BTreeMap<String, SmsProviderConfig>,
}

fn default_sms_provider() -> String {
    "tencent".to_string()
}

fn default_sms_code_param() -> String {
    "code".to_string()
}

impl Default for SmsSettings {
    fn default() -> Self {
        Self {
            provider: default_sms_provider(),
            secret_id: String::new(),
            secret_key: String::new(),
            sdk_app_id: String::new(),
            sign_name: String::new(),
            template_id: String::new(),
            balance_template_id: String::new(),
            code_param: default_sms_code_param(),
            providers: std::collections::BTreeMap::new(),
        }
    }
}

impl SmsSettings {
    /// 规范化当前生效服务商标识（去空白并转小写，空值默认 tencent）
    pub fn normalized_provider(&self) -> String {
        let p = self.provider.trim().to_ascii_lowercase();
        if p.is_empty() {
            default_sms_provider()
        } else {
            p
        }
    }

    /// 提取顶层镜像字段作为单个服务商配置快照
    pub fn top_level_config(&self) -> SmsProviderConfig {
        SmsProviderConfig {
            secret_id: self.secret_id.clone(),
            secret_key: self.secret_key.clone(),
            sdk_app_id: self.sdk_app_id.clone(),
            sign_name: self.sign_name.clone(),
            template_id: self.template_id.clone(),
            balance_template_id: self.balance_template_id.clone(),
            code_param: self.code_param_effective().to_string(),
        }
    }

    /// 懒迁移旧版扁平配置：若旧库尚未写入 providers，则将当前顶层非空配置归档到对应 provider 槽位
    pub fn ensure_legacy_migrated(&mut self) {
        let key = self.normalized_provider();
        self.provider = key.clone();
        let has_value = [
            &self.secret_id,
            &self.secret_key,
            &self.sdk_app_id,
            &self.sign_name,
            &self.template_id,
            &self.balance_template_id,
        ]
        .iter()
        .any(|s| !s.trim().is_empty());
        if has_value && !self.providers.contains_key(&key) {
            self.providers.insert(key, self.top_level_config());
        }
    }

    /// 将当前激活服务商的配置同步回顶层镜像字段（保证发送、通知、测试与旧消费端无感兼容）
    pub fn sync_active_to_top_level(&mut self) {
        let key = self.normalized_provider();
        self.provider = key.clone();
        let active = self.providers.get(&key).cloned().unwrap_or_default();
        self.secret_id = active.secret_id;
        self.secret_key = active.secret_key;
        self.sdk_app_id = active.sdk_app_id;
        self.sign_name = active.sign_name;
        self.template_id = active.template_id;
        self.balance_template_id = active.balance_template_id;
        self.code_param = if active.code_param.trim().is_empty() {
            default_sms_code_param()
        } else {
            active.code_param
        };
    }

    pub fn is_volcengine(&self) -> bool {
        self.provider.trim().eq_ignore_ascii_case("volcengine")
    }

    pub fn credentials_configured(&self) -> bool {
        !self.secret_id.trim().is_empty() && !self.secret_key.trim().is_empty()
    }

    /// 是否已配置余额提醒模板（开启短信余额提醒前的前置条件）
    pub fn balance_template_configured(&self) -> bool {
        !self.balance_template_id.trim().is_empty()
    }

    /// 发送时使用的余额模板 ID（去空白）
    pub fn balance_template_id_effective(&self) -> &str {
        self.balance_template_id.trim()
    }

    /// 火山验证码变量名（与控制台变量名一致，如 1 / code，勿带 ${}）
    pub fn code_param_effective(&self) -> &str {
        let p = self.code_param.trim();
        if p.is_empty() {
            "code"
        } else {
            p
        }
    }
}

/// 充值直升等级阶梯规则
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
pub struct RechargeUpgradeRule {
    /// 规则类型："single"（一次性充值达到该金额）或 "cumulative"（累计充值满该金额）；为空时回退跟随全局 recharge_upgrade_basis
    #[serde(default)]
    pub rule_type: String,
    /// 达标充值金额（> 0）
    #[serde(default)]
    pub min_amount: f64,
    /// 直升目标用户等级 group_key
    #[serde(default)]
    pub target_group_key: String,
}

/// 营销设置
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct MarketingSettings {
    #[serde(default)]
    pub enable_registration_gift: bool,
    /// 同一个 IP 注册不重复赠送（默认开启）
    #[serde(default = "default_gift_unique_ip")]
    pub gift_unique_ip: bool,
    /// 同一个 IP 注册不重复赠送限制小时数（默认 48 小时）
    #[serde(default = "default_gift_unique_ip_hours")]
    pub gift_unique_ip_hours: i64,
    /// 是否开启用户端兑换码功能
    #[serde(default)]
    pub enable_redemption: bool,
    #[serde(default = "default_gift_mode")]
    pub gift_mode: String, // "fixed" or "random"
    #[serde(default)]
    pub fixed_amount: f64,
    #[serde(default)]
    pub min_amount: f64,
    #[serde(default)]
    pub max_amount: f64,
    /// 是否开启充值直升用户等级
    #[serde(default)]
    pub enable_recharge_level_upgrade: bool,
    /// 充值直升金额判定口径："single"（单笔充值，默认）或 "cumulative"（历史累计在线充值）
    #[serde(default = "default_recharge_upgrade_basis")]
    pub recharge_upgrade_basis: String,
    /// 除默认等级外，额外允许被直升升级的原用户等级 group_key 列表
    #[serde(default)]
    pub recharge_upgrade_allowed_groups: Vec<String>,
    /// 充值直升阶梯规则列表
    #[serde(default)]
    pub recharge_upgrade_rules: Vec<RechargeUpgradeRule>,
}

impl Default for MarketingSettings {
    fn default() -> Self {
        Self {
            enable_registration_gift: false,
            gift_unique_ip: default_gift_unique_ip(),
            gift_unique_ip_hours: default_gift_unique_ip_hours(),
            enable_redemption: false,
            gift_mode: default_gift_mode(),
            fixed_amount: 0.0,
            min_amount: 0.0,
            max_amount: 0.0,
            enable_recharge_level_upgrade: false,
            recharge_upgrade_basis: default_recharge_upgrade_basis(),
            recharge_upgrade_allowed_groups: Vec::new(),
            recharge_upgrade_rules: Vec::new(),
        }
    }
}

fn default_gift_unique_ip() -> bool {
    true
}

fn default_gift_unique_ip_hours() -> i64 {
    48
}

fn default_gift_mode() -> String {
    "fixed".to_string()
}

fn default_recharge_upgrade_basis() -> String {
    "single".to_string()
}

/// 统计用户历史累计「真实在线充值」总额的统一 SQL（排除团队划转、手工调整、赠送、佣金划转、兑换码、卡券与方舟视频扣退流水）
pub const ONLINE_RECHARGE_CUMULATIVE_SQL: &str =
    "SELECT COALESCE(SUM(amount), 0.0)::float8 FROM recharge_records \
     WHERE user_id = ? AND amount > 0 AND COALESCE(wallet_type, 'system') = 'system' \
       AND recharge_type NOT IN ('manual', 'transfer', 'team', 'gift', 'registration', 'commission', 'redemption', 'redemption_refund', 'model_voucher', 'coupon_purchase', 'coupon_pack', 'coupon_subscription', 'ark_video_consume', 'ark_video_refund')";

/// 解析单条充值直升规则的有效口径（"single" 或 "cumulative"）
pub fn effective_recharge_rule_type<'a>(
    rule: &'a RechargeUpgradeRule,
    fallback_basis: &'a str,
) -> &'a str {
    let rt = rule.rule_type.trim();
    if rt == "cumulative" || rt == "single" {
        rt
    } else if fallback_basis.trim() == "cumulative" {
        "cumulative"
    } else {
        "single"
    }
}

/// 数据库连接设置
#[derive(Debug, Serialize, Deserialize, Clone, Default, PartialEq, Eq)]
pub struct DatabaseSettings {
    #[serde(default)]
    pub db_type: String, // "postgres"
    #[serde(default)]
    pub host: String,
    #[serde(default)]
    pub port: u16,
    #[serde(default)]
    pub database: String,
    #[serde(default)]
    pub username: String,
    #[serde(default, deserialize_with = "crate::auth::upstream_crypto::de_decrypt_secret")]
    pub password: String,
    #[serde(default)]
    pub ssl_mode: bool,
}

/// 微信支付设置
#[derive(Debug, Serialize, Deserialize, Clone, Default)]
pub struct PaymentWechatSettings {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub mchid: String,
    #[serde(default)]
    pub appid: String,
    #[serde(default, deserialize_with = "crate::auth::upstream_crypto::de_decrypt_secret")]
    pub api_v3_key: String,
    #[serde(default)]
    pub cert_serial_no: String,
    #[serde(default, deserialize_with = "crate::auth::upstream_crypto::de_decrypt_secret")]
    pub private_key: String,
    /// 微信支付公钥 ID（`PUB_KEY_ID_` 开头）。新商户号验回调必填，老商户号留空。
    #[serde(default)]
    pub public_key_id: String,
    /// 微信支付公钥 PEM（`BEGIN PUBLIC KEY`）。与 `public_key_id` 成对。
    #[serde(default)]
    pub public_key: String,
}

/// 支付宝设置
#[derive(Debug, Serialize, Deserialize, Clone, Default)]
pub struct PaymentAlipaySettings {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub app_id: String,
    #[serde(default, deserialize_with = "crate::auth::upstream_crypto::de_decrypt_secret")]
    pub private_key: String,
    #[serde(default)]
    pub alipay_public_key: String,
    #[serde(default = "default_sign_type")]
    pub sign_type: String,
}

fn default_sign_type() -> String {
    "RSA2".to_string()
}

/// Stripe 支付设置
#[derive(Debug, Serialize, Deserialize, Clone, Default)]
pub struct PaymentStripeSettings {
    #[serde(default)]
    pub enabled: bool,
    /// Stripe Secret Key (sk_live_xxx 或 sk_test_xxx)
    #[serde(default, deserialize_with = "crate::auth::upstream_crypto::de_decrypt_secret")]
    pub secret_key: String,
    /// Stripe Publishable Key (pk_live_xxx 或 pk_test_xxx)
    #[serde(default)]
    pub publishable_key: String,
    /// Stripe Webhook Signing Secret (whsec_xxx)
    #[serde(default, deserialize_with = "crate::auth::upstream_crypto::de_decrypt_secret")]
    pub webhook_secret: String,
}

/// Anyway（MoR 托管收银台）支付设置
#[derive(Debug, Serialize, Deserialize, Clone, Default)]
pub struct PaymentAnywaySettings {
    #[serde(default)]
    pub enabled: bool,
    /// Merchant API Key (ak_xxx)，属于 Anyway 组织；下单与回查订单都用它
    #[serde(default, deserialize_with = "crate::auth::upstream_crypto::de_decrypt_secret")]
    pub api_key: String,
}

/// Infini 托管收银台。私钥签署收单请求，Webhook Secret 用于验证商户通知。
#[derive(Debug, Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct PaymentInfiniSettings {
    pub enabled: bool,
    pub key_id: String,
    #[serde(default, deserialize_with = "crate::auth::upstream_crypto::de_decrypt_secret")]
    pub merchant_private_key: String,
    #[serde(default, deserialize_with = "crate::auth::upstream_crypto::de_decrypt_secret")]
    pub webhook_secret: String,
}

impl PaymentInfiniSettings {
    pub fn credentials_configured(&self) -> bool {
        let id = self.key_id.trim();
        id.len() == 32 && id.bytes().all(|c| b"123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz".contains(&c))
            && !self.merchant_private_key.trim().is_empty()
            && !self.webhook_secret.trim().is_empty()
    }
}

fn default_crypto_exchange_rate() -> f64 {
    1.0
}

/// HyperBC 加密货币支付设置
#[derive(Debug, Serialize, Deserialize, Clone, Default)]
pub struct PaymentHyperbcSettings {
    #[serde(default)]
    pub enabled: bool,
    /// CipherBC 分配的 APP_ID
    #[serde(default)]
    pub app_id: String,
    /// 商户 RSA 私钥 (PEM 格式，用于请求签名)
    #[serde(default, deserialize_with = "crate::auth::upstream_crypto::de_decrypt_secret")]
    pub merchant_private_key: String,
    /// CipherBC 平台 RSA 公钥 (PEM 格式，用于验证回调签名)
    #[serde(default)]
    pub hyperbc_public_key: String,
    /// API 接口地址
    #[serde(default = "default_hyperbc_api_url")]
    pub api_url: String,
    /// USDT/加密货币 兑换系统货币的汇率
    #[serde(default = "default_crypto_exchange_rate")]
    pub crypto_exchange_rate: f64,
}

fn default_hyperbc_api_url() -> String {
    "https://api.hyperbc.com".to_string()
}

/// 通联支付设置
#[derive(Debug, Serialize, Deserialize, Clone, Default)]
pub struct PaymentAllinpaySettings {
    /// 是否启用通联支付方式
    #[serde(default)]
    pub enabled: bool,
    /// 实际交易商户号 (cusid)
    #[serde(default)]
    pub cusid: String,
    /// 平台分配的应用ID (appid)
    #[serde(default)]
    pub appid: String,
    /// 商户 RSA 私钥 (PKCS#1 Base64/PEM，对应通联「RSA公钥」栏位上传的商户公钥)
    #[serde(default, deserialize_with = "crate::auth::upstream_crypto::de_decrypt_secret")]
    pub merchant_private_key: String,
    /// 通联平台 RSA 公钥 (PEM，填商服「通联RSA公钥」，用于回调/查询验签)
    #[serde(default)]
    pub allinpay_public_key: String,
    /// 签名类型固定为 RSA（SHA1WithRSA）；保留字段以兼容已存配置
    #[serde(default = "default_allinpay_sign_type")]
    pub sign_type: String,
    /// 接口网关地址
    #[serde(default = "default_allinpay_api_url")]
    pub api_url: String,
    /// 统一支付业务接口协议版本
    #[serde(default = "default_allinpay_version")]
    pub version: String,
}

fn default_allinpay_api_url() -> String {
    "https://vsp.allinpay.com/apiweb".to_string()
}

fn default_allinpay_version() -> String {
    "11".to_string()
}

fn default_allinpay_sign_type() -> String {
    "RSA".to_string()
}

/// 拉卡拉支付设置
#[derive(Debug, Serialize, Deserialize, Clone, Default)]
pub struct PaymentLakalaSettings {
    /// 是否启用拉卡拉支付方式
    #[serde(default)]
    pub enabled: bool,
    /// 开放平台应用 ID (appid，如 OP10000000)
    #[serde(default)]
    pub appid: String,
    /// 机构号 (org_no，如 100000)
    #[serde(default)]
    pub org_no: String,
    /// 实际交易商户号 (merchant_no，15位，如 822000000000001)
    #[serde(default)]
    pub merchant_no: String,
    /// 结算终端号 (term_no，8位，如 P0000001)
    #[serde(default)]
    pub term_no: String,
    /// 商户证书序列号 (serial_no，如 0123456789AB)
    #[serde(default)]
    pub serial_no: String,
    /// 商户 RSA 私钥 (PKCS#8 Base64/PEM)
    #[serde(default, deserialize_with = "crate::auth::upstream_crypto::de_decrypt_secret")]
    pub merchant_private_key: String,
    /// 拉卡拉平台 RSA 公钥 (PEM，用于回调验签)
    #[serde(default)]
    pub lakala_public_key: String,
    /// 接口网关地址 (默认 https://s2.lakala.com)
    #[serde(default = "default_lakala_api_url")]
    pub api_url: String,
}

fn default_lakala_api_url() -> String {
    "https://s2.lakala.com".to_string()
}

/// Antom（蚂蚁国际）全球支付设置
#[derive(Debug, Serialize, Deserialize, Clone, Default)]
pub struct PaymentAntomSettings {
    /// 是否启用 Antom 支付方式
    #[serde(default)]
    pub enabled: bool,
    /// Client ID (商户ID，沙箱环境通常以 SANDBOX_ 开头)
    #[serde(default)]
    pub client_id: String,
    /// 商户 RSA 私钥 (PKCS#8 或 PKCS#1 Base64/PEM)
    #[serde(default, deserialize_with = "crate::auth::upstream_crypto::de_decrypt_secret")]
    pub merchant_private_key: String,
    /// Antom 平台 RSA 公钥 (Base64/PEM，用于异步通知与响应验签)
    #[serde(default)]
    pub antom_public_key: String,
    /// 密钥版本号 (默认 1)
    #[serde(default = "default_antom_key_version")]
    pub key_version: String,
    /// 接口网关地址 (默认 https://open-sea-global.alipay.com)
    #[serde(default = "default_antom_api_url")]
    pub api_url: String,
}

fn default_antom_key_version() -> String {
    "1".to_string()
}

fn default_antom_api_url() -> String {
    "https://open-sea-global.alipay.com".to_string()
}

/// 支付容灾策略项（可配置多套策略，全局最多启用 1 套生效）
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Default)]
pub struct PaymentFailoverPolicy {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    /// 是否启用该容灾策略（全局最多仅 1 个策略可处于启用状态）
    #[serde(default)]
    pub enabled: bool,
    /// 异常下线监控渠道 ID 列表
    #[serde(default)]
    pub auto_offline_channels: Vec<String>,
    /// 备用接管渠道 ID 列表
    #[serde(default)]
    pub backup_channels: Vec<String>,
}

/// 支付渠道用户端展示配置（与各 payment_* 密钥配置解耦）
#[derive(Debug, Serialize, Deserialize, Clone, Default)]
pub struct PaymentChannelsUiSettings {
    #[serde(default)]
    pub channels: Vec<PaymentChannelUiItem>,
    #[serde(default)]
    pub failover_policies: Vec<PaymentFailoverPolicy>,
    /// 充值弹窗卡片顺序。含拉卡拉、Antom 平铺卡片。空则仍按渠道 sort_order。
    #[serde(default)]
    pub display_order: Vec<String>,
}

/// 单个支付渠道的展示与排序
///
/// - 普通渠道 id 即用户端 payment_method（如 alipay / wechat）
/// - 通联聚合渠道 id 为 `allinpay`；实际下单仍用 `allinpay_wechat` / `allinpay_alipay`
/// - 拉卡拉聚合渠道 id 为 `lakala`；实际下单用 `lakala_wechat` / `lakala_alipay` / `lakala`
#[derive(Debug, Serialize, Deserialize, Clone, Default)]
pub struct PaymentChannelUiItem {
    #[serde(default)]
    pub id: String,
    /// 排序权重，数字越大越靠前
    #[serde(default)]
    pub sort_order: i64,
    #[serde(default)]
    pub enabled: bool,
    /// 用户端中文显示名称；空则使用系统默认
    #[serde(default)]
    pub display_name: Option<String>,
    /// 用户端英文显示名称；空则使用系统默认。非中文站点语言使用此字段
    #[serde(default)]
    pub display_name_en: Option<String>,
    /// 用户端中文副标题/角标；空则使用系统默认
    #[serde(default)]
    pub subtitle: Option<String>,
    /// 用户端英文副标题/角标；空则使用系统默认
    #[serde(default)]
    pub subtitle_en: Option<String>,
    /// Logo 图片 URL；空则使用系统默认图标
    #[serde(default)]
    pub logo_url: Option<String>,
    /// 充值金额显示颜色，未配置时为红色
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub amount_color: Option<String>,
    /// 通联子渠道：微信（仅 id=allinpay 有效）
    #[serde(default = "default_true")]
    pub allinpay_wechat_enabled: bool,
    /// 通联子渠道：支付宝（仅 id=allinpay 有效）
    #[serde(default = "default_true")]
    pub allinpay_alipay_enabled: bool,
    /// 拉卡拉：微信是否在勾选列表中。旧配置的开关会在读取时折进勾选，不再单独控制。
    #[serde(default = "default_true")]
    pub lakala_wechat_enabled: bool,
    /// 拉卡拉：支付宝是否在勾选列表中。旧配置的开关会在读取时折进勾选，不再单独控制。
    #[serde(default = "default_true")]
    pub lakala_alipay_enabled: bool,
    /// 拉卡拉：是否在用户充值页平级独立展示微信与支付宝子渠道卡片
    #[serde(default)]
    pub lakala_show_sub_channels: bool,
    /// 拉卡拉：平级展示时是否仍显示聚合收银台本体。缺省显示。
    #[serde(default = "default_true")]
    pub lakala_show_parent: bool,
    /// 拉卡拉聚合支付前端展示支持的官方渠道 Logo 列表（如 wechat, alipay, unionpay 等）
    #[serde(default)]
    pub lakala_supported_logos: Option<Vec<String>>,
    /// Antom：是否在用户充值页平级展示已勾选的支付方式。缺省关闭，下单仍用 antom + antom_method。
    #[serde(default)]
    pub antom_show_sub_channels: bool,
    /// Antom：平级展示时是否仍显示主卡片。缺省显示。
    #[serde(default = "default_true")]
    pub antom_show_parent: bool,
    /// 渠道收款币种（按顺序优先）；空则使用渠道默认能力，见 `services::fx_rates`
    #[serde(default)]
    pub currencies: Option<Vec<String>>,
    /// 开启后，该渠道的钱包充值使用下面的最小/最大金额，不再使用全局通用充值设置
    #[serde(default)]
    pub recharge_limit_enabled: bool,
    /// 渠道最小充值（站点默认货币）。仅 `recharge_limit_enabled` 时生效；0 表示不限制
    #[serde(default)]
    pub min_recharge_amount: f64,
    /// 渠道最大充值（站点默认货币）。仅 `recharge_limit_enabled` 时生效；0 表示不限制
    #[serde(default)]
    pub max_recharge_amount: f64,
    /// 开启后，钱包充值在到账金额之外按 `fee_percent` 加收手续费（用户承担，不入余额）
    #[serde(default)]
    pub fee_enabled: bool,
    /// 手续费百分比，3 表示 3%。仅 `fee_enabled` 时生效
    #[serde(default)]
    pub fee_percent: f64,
    /// 是否作为备用支付渠道：当其他启用「异常自动下线」的渠道故障熔断时，自动启用本渠道
    #[serde(default)]
    pub is_backup: bool,
    /// 是否启用异常自动下线：本渠道连续触发上游故障达阈值且存在健康备用渠道接管时自动下线
    #[serde(default)]
    pub auto_offline_enabled: bool,
    /// 是否当前处于因故障自动下线的熔断状态（只读运行期状态，手动重开渠道自动解除）
    #[serde(default)]
    pub fault_offline: bool,
}

/// 单条支付渠道故障与自动容灾日志（每个主渠道最多保留最新 10 条）
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Default)]
pub struct PaymentChannelFaultLog {
    #[serde(default)]
    pub id: String,
    /// 发生时间（UTC / YYYY-MM-DD HH:MM:SS）
    #[serde(default)]
    pub created_at: String,
    /// 所属主渠道 ID（alipay / wechat / allinpay / lakala / antom / stripe / anyway / hyperbc）
    #[serde(default)]
    pub channel_id: String,
    /// 所属支付渠道展示名称（如 "拉卡拉支付" / "支付宝"）
    #[serde(default)]
    pub channel_name: String,
    /// 实际触发的下单方式（如 lakala_wechat / allinpay_alipay / wechat）
    #[serde(default)]
    pub payment_method: String,
    /// 关联订单号
    #[serde(default)]
    pub out_trade_no: String,
    /// 订单应付金额展示（如 "50.00 CNY"）
    #[serde(default)]
    pub amount_display: String,
    /// 触发用户 UID
    #[serde(default)]
    pub user_id: String,
    /// 故障级别："fatal"（致命封控/权限/密钥错误，连续2次下线） | "transient"（网关超时/5xx，连续5次下线）
    #[serde(default)]
    pub fault_level: String,
    /// 当前连续失败进度（如 "1/2"、"3/5"）
    #[serde(default)]
    pub progress: String,
    /// 执行动作："recorded"（记录异常） | "auto_offline"（自动下线并切备用） | "retained_no_backup"（达阈值但无可用备用，保底留存）
    #[serde(default)]
    pub action: String,
    /// 本次自动唤醒或已在线接管的备用渠道名称列表
    #[serde(default)]
    pub activated_backups: Vec<String>,
    /// 上游原始错误摘要
    #[serde(default)]
    pub error_message: String,
}

/// 单个支付渠道的运行期故障状态与日志队列（持久化于 settings.payment_channel_faults）
#[derive(Debug, Serialize, Deserialize, Clone, Default)]
pub struct PaymentChannelFaultState {
    /// 当前是否处于因故障自动下线的熔断锁状态（排除在备用唤醒名单之外；管理员手动重开渠道时清除）
    #[serde(default)]
    pub fault_offline: bool,
    /// 最近一次自动下线时间
    #[serde(default)]
    pub fault_offline_at: Option<String>,
    /// 最近一次自动下线原因摘要
    #[serde(default)]
    pub fault_reason: Option<String>,
    /// 最近一次自动下线命中的熔断规则说明（如 "10 分钟内累计 2 次致命封控/鉴权异常 (2/2)"）
    #[serde(default)]
    pub fault_rule: Option<String>,
    /// 管理员是否已点击「我知道了」关闭顶部熔断告警横幅（仅隐藏横幅提示，不恢复故障渠道上线）
    #[serde(default)]
    pub alert_dismissed: bool,
    /// 最近一次自动下线时启用/接管的备用渠道名称列表
    #[serde(default)]
    pub activated_backups: Vec<String>,
    /// 10 分钟窗口内连续异常总次数
    #[serde(default)]
    pub consecutive_failures: i64,
    /// 10 分钟窗口内连续致命封控异常次数
    #[serde(default)]
    pub consecutive_fatal_failures: i64,
    /// 最近一次异常时间戳（UTC 秒）
    #[serde(default)]
    pub last_failure_ts: i64,
    /// 最近一次异常的用户 UID（用于同用户 10 秒防连点去重）
    #[serde(default)]
    pub last_failure_user_id: String,
    /// 故障日志队列（最新在前，最多保留 10 条）
    #[serde(default)]
    pub logs: Vec<PaymentChannelFaultLog>,
}

/// 全渠道故障状态与日志映射（settings key: "payment_channel_faults"）
#[derive(Debug, Serialize, Deserialize, Clone, Default)]
pub struct PaymentChannelFaultsSettings {
    #[serde(default)]
    pub channels: std::collections::BTreeMap<String, PaymentChannelFaultState>,
}

/// 公开支付渠道（不含密钥）
#[derive(Debug, Serialize, Deserialize, Clone, Default)]
pub struct PublicPaymentChannel {
    pub id: String,
    pub sort_order: i64,
    pub enabled: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display_name_en: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subtitle: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subtitle_en: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub logo_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub amount_color: Option<String>,
    /// 通联已开启的子渠道 payment_method 列表（如 allinpay_wechat）
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub allinpay_methods: Vec<String>,
    /// 拉卡拉已开启的子渠道 payment_method 列表（如 lakala_wechat, lakala_alipay）
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lakala_methods: Vec<String>,
    /// 拉卡拉：是否在用户充值页平级独立展示微信与支付宝子渠道卡片
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub lakala_show_sub_channels: bool,
    /// 拉卡拉：平级展示时是否仍显示聚合收银台本体。为真时省略，前端按显示处理。
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub lakala_show_parent: bool,
    /// 拉卡拉聚合支付前端展示支持的官方渠道 Logo 列表
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lakala_supported_logos: Vec<String>,
    /// Antom：是否在用户充值页平级展示已勾选的支付方式
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub antom_show_sub_channels: bool,
    /// Antom：平级展示时是否仍显示主卡片。为真时省略，前端按显示处理。
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub antom_show_parent: bool,
    /// 渠道可收款币种
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub currencies: Vec<String>,
    /// 按站点默认货币下单时，该渠道实际收款币种
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pay_currency: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pay_currency_symbol: Option<String>,
    /// 1 默认货币 = pay_rate 收款币种（跨币种时已含加价；同币种为 1）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pay_rate: Option<f64>,
    /// 收款币种最小单位小数位
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pay_decimals: Option<u32>,
    /// 是否启用渠道单独充值限额；关闭时前端沿用全局最小/最大充值
    #[serde(default)]
    pub recharge_limit_enabled: bool,
    #[serde(default)]
    pub min_recharge_amount: f64,
    #[serde(default)]
    pub max_recharge_amount: f64,
    /// 钱包充值手续费百分比；仅渠道开启手续费且大于 0 时下发
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fee_percent: Option<f64>,
}

/// 系统内置支付渠道 ID 与默认排序（越大越靠前）
pub fn payment_channel_catalog() -> &'static [(&'static str, i64)] {
    &[
        ("alipay", 70),
        ("wechat", 60),
        ("allinpay", 50),
        ("lakala", 45),
        ("antom", 35),
        ("artsapi_pay", 34),
        ("stripe", 30),
        ("anyway", 20),
        ("infini", 15),
        ("hyperbc", 10),
    ]
}

fn trim_opt(s: &Option<String>) -> Option<String> {
    s.as_ref()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

impl PaymentChannelUiItem {
    pub fn normalized_display(&self) -> Option<String> {
        trim_opt(&self.display_name)
    }

    pub fn normalized_display_en(&self) -> Option<String> {
        trim_opt(&self.display_name_en)
    }

    pub fn normalized_subtitle(&self) -> Option<String> {
        trim_opt(&self.subtitle)
    }

    pub fn normalized_subtitle_en(&self) -> Option<String> {
        trim_opt(&self.subtitle_en)
    }

    pub fn normalized_logo_url(&self) -> Option<String> {
        trim_opt(&self.logo_url)
    }

    /// 生效的手续费百分比：开关打开且为有限正数时才返回
    pub fn effective_fee_percent(&self) -> Option<f64> {
        (self.fee_enabled && self.fee_percent.is_finite() && self.fee_percent > 0.0)
            .then_some(self.fee_percent)
    }

    pub fn allinpay_methods(&self) -> Vec<String> {
        let mut methods = Vec::new();
        if self.allinpay_wechat_enabled {
            methods.push("allinpay_wechat".to_string());
        }
        if self.allinpay_alipay_enabled {
            methods.push("allinpay_alipay".to_string());
        }
        methods
    }

    pub fn lakala_methods(&self) -> Vec<String> {
        self.lakala_supported_logos
            .clone()
            .unwrap_or_else(|| vec!["wechat".to_string(), "alipay".to_string()])
            .into_iter()
            .filter(|key| !key.is_empty())
            .map(|key| format!("lakala_{key}"))
            .collect()
    }
}

/// 微信、支付宝与其它拉卡拉方式一样，只看勾选。
/// 旧数据里开关关掉但图标仍勾着时，把对应勾选去掉。
/// 主渠道开着且两个开关都关，是旧读取逻辑抬成双开的结果，不按「用户关掉」处理。
fn reconcile_lakala_subchannels(item: &mut PaymentChannelUiItem) {
    let mut logos = item
        .lakala_supported_logos
        .clone()
        .unwrap_or_else(|| vec!["wechat".to_string(), "alipay".to_string()]);
    let both_off = !item.lakala_wechat_enabled && !item.lakala_alipay_enabled;
    if !(item.enabled && both_off) {
        if !item.lakala_wechat_enabled {
            logos.retain(|key| key != "wechat");
        }
        if !item.lakala_alipay_enabled {
            logos.retain(|key| key != "alipay");
        }
    }
    item.lakala_wechat_enabled = logos.iter().any(|key| key == "wechat");
    item.lakala_alipay_enabled = logos.iter().any(|key| key == "alipay");
    item.lakala_supported_logos = Some(logos);
}

/// 用已存配置合并内置渠道目录；兼容旧版拆分的 allinpay_wechat / allinpay_alipay
pub fn merge_payment_channels_ui(
    saved: Option<PaymentChannelsUiSettings>,
    gateway: &PaymentGatewayEnableFlags,
) -> PaymentChannelsUiSettings {
    let saved_val = saved.unwrap_or_default();
    let mut failover_policies = saved_val.failover_policies;
    let mut by_id: std::collections::HashMap<String, PaymentChannelUiItem> = saved_val
        .channels
        .into_iter()
        .filter(|c| !c.id.trim().is_empty())
        .map(|c| (c.id.clone(), c))
        .collect();

    // 旧数据：两个通联子渠道 → 合并为 allinpay
    let legacy_wechat = by_id.remove("allinpay_wechat");
    let legacy_alipay = by_id.remove("allinpay_alipay");
    if !by_id.contains_key("allinpay") && (legacy_wechat.is_some() || legacy_alipay.is_some()) {
        let lw = legacy_wechat.as_ref();
        let la = legacy_alipay.as_ref();
        let sort_order = lw
            .map(|c| c.sort_order)
            .into_iter()
            .chain(la.map(|c| c.sort_order))
            .max()
            .unwrap_or(50);
        let enabled =
            lw.map(|c| c.enabled).unwrap_or(false) || la.map(|c| c.enabled).unwrap_or(false);
        let display = lw
            .and_then(|c| c.normalized_display())
            .or_else(|| la.and_then(|c| c.normalized_display()));
        let display_en = lw
            .and_then(|c| c.normalized_display_en())
            .or_else(|| la.and_then(|c| c.normalized_display_en()));
        let subtitle = lw
            .and_then(|c| c.normalized_subtitle())
            .or_else(|| la.and_then(|c| c.normalized_subtitle()));
        let subtitle_en = lw
            .and_then(|c| c.normalized_subtitle_en())
            .or_else(|| la.and_then(|c| c.normalized_subtitle_en()));
        let logo = lw
            .and_then(|c| c.normalized_logo_url())
            .or_else(|| la.and_then(|c| c.normalized_logo_url()));
        by_id.insert(
            "allinpay".to_string(),
            PaymentChannelUiItem {
                id: "allinpay".to_string(),
                sort_order,
                enabled,
                display_name: display,
                display_name_en: display_en,
                subtitle,
                subtitle_en,
                logo_url: logo,
                amount_color: None,
                allinpay_wechat_enabled: lw.map(|c| c.enabled).unwrap_or(gateway.allinpay),
                allinpay_alipay_enabled: la.map(|c| c.enabled).unwrap_or(gateway.allinpay),
                lakala_wechat_enabled: true,
                lakala_alipay_enabled: true,
                lakala_show_sub_channels: false,
                lakala_show_parent: true,
                lakala_supported_logos: Some(vec!["wechat".to_string(), "alipay".to_string()]),
                antom_show_sub_channels: false,
                antom_show_parent: true,
                currencies: None,
                recharge_limit_enabled: false,
                min_recharge_amount: 0.0,
                max_recharge_amount: 0.0,
                fee_enabled: false,
                fee_percent: 0.0,
                is_backup: false,
                auto_offline_enabled: false,
                fault_offline: false,
            },
        );
    }

    let mut channels = Vec::with_capacity(payment_channel_catalog().len());
    for &(id, default_sort) in payment_channel_catalog() {
        if let Some(mut item) = by_id.remove(id) {
            if item.id.is_empty() {
                item.id = id.to_string();
            }
            if id == "allinpay"
                && !item.allinpay_wechat_enabled
                && !item.allinpay_alipay_enabled
                && item.enabled
            {
                // 开启主开关但未指定子渠道时，默认两边都开
                item.allinpay_wechat_enabled = true;
                item.allinpay_alipay_enabled = true;
            }
            if let Some(authorized) = gateway.artsapi_pay.as_ref().filter(|codes| id == "artsapi_pay" && !codes.is_empty()) {
                let selected = item.currencies.get_or_insert_with(Vec::new);
                if selected.is_empty() {
                    selected.clone_from(authorized);
                } else {
                    selected.retain(|currency| authorized.contains(currency));
                    item.enabled &= !selected.is_empty();
                }
            }
            if id == "lakala" {
                reconcile_lakala_subchannels(&mut item);
            }
            if item.enabled {
                item.fault_offline = false;
            }
            channels.push(item);
        } else {
            let gateway_on = gateway.default_enabled_for(id);
            channels.push(PaymentChannelUiItem {
                id: id.to_string(),
                sort_order: default_sort,
                enabled: gateway_on,
                display_name: None,
                display_name_en: None,
                subtitle: None,
                subtitle_en: None,
                logo_url: None,
                amount_color: None,
                allinpay_wechat_enabled: true,
                allinpay_alipay_enabled: true,
                lakala_wechat_enabled: true,
                lakala_alipay_enabled: true,
                lakala_show_sub_channels: false,
                lakala_show_parent: true,
                lakala_supported_logos: if id == "lakala" {
                    Some(vec!["wechat".to_string(), "alipay".to_string()])
                } else {
                    None
                },
                antom_show_sub_channels: false,
                antom_show_parent: true,
                currencies: None,
                recharge_limit_enabled: false,
                min_recharge_amount: 0.0,
                max_recharge_amount: 0.0,
                fee_enabled: false,
                fee_percent: 0.0,
                is_backup: false,
                auto_offline_enabled: false,
                fault_offline: false,
            });
        }
    }
    if failover_policies.is_empty() {
        let auto_offline_channels: Vec<String> = channels
            .iter()
            .filter(|c| c.auto_offline_enabled)
            .map(|c| c.id.clone())
            .collect();
        let backup_channels: Vec<String> = channels
            .iter()
            .filter(|c| c.is_backup)
            .map(|c| c.id.clone())
            .collect();
        if !auto_offline_channels.is_empty() || !backup_channels.is_empty() {
            failover_policies.push(PaymentFailoverPolicy {
                id: "policy_default".to_string(),
                name: "默认容灾策略".to_string(),
                enabled: true,
                auto_offline_channels,
                backup_channels,
            });
        }
    } else {
        // 全局最多仅允许 1 个策略处于启用状态，并将生效策略同步至各渠道的 auto_offline_enabled / is_backup
        let mut seen_enabled = false;
        for p in &mut failover_policies {
            if p.enabled {
                if seen_enabled {
                    p.enabled = false;
                } else {
                    seen_enabled = true;
                }
            }
        }
        let active_policy = failover_policies.iter().find(|p| p.enabled);
        for ch in &mut channels {
            ch.auto_offline_enabled = active_policy
                .is_some_and(|p| p.auto_offline_channels.iter().any(|id| id == &ch.id));
            ch.is_backup =
                active_policy.is_some_and(|p| p.backup_channels.iter().any(|id| id == &ch.id));
        }
    }
    PaymentChannelsUiSettings {
        channels,
        failover_policies,
        display_order: saved_val.display_order,
    }
}

/// 各网关当前启用状态（用于补齐渠道默认 enabled）
#[derive(Debug, Clone, Default)]
pub struct PaymentGatewayEnableFlags {
    pub wechat: bool,
    pub alipay: bool,
    pub stripe: bool,
    pub hyperbc: bool,
    pub allinpay: bool,
    pub anyway: bool,
    pub infini: bool,
    pub lakala: bool,
    pub antom: bool,
    pub artsapi_pay: Option<Vec<String>>,
}

impl PaymentGatewayEnableFlags {
    pub fn default_enabled_for(&self, channel_id: &str) -> bool {
        match channel_id {
            "wechat" => self.wechat,
            "alipay" => self.alipay,
            "stripe" => self.stripe,
            "hyperbc" => self.hyperbc,
            "anyway" => self.anyway,
            "infini" => self.infini,
            "allinpay" => self.allinpay,
            "lakala" => self.lakala,
            "antom" => self.antom,
            _ => false,
        }
    }

    pub fn gateway_ready_for(&self, channel_id: &str) -> bool {
        if channel_id == "artsapi_pay" { self.artsapi_pay.is_some() } else { self.default_enabled_for(channel_id) }
    }
}

/// 计算公开渠道列表：渠道 enabled ∧ 对应网关 enabled
pub fn build_public_payment_channels(
    ui: &PaymentChannelsUiSettings,
    gateway: &PaymentGatewayEnableFlags,
) -> Vec<PublicPaymentChannel> {
    let mut list: Vec<PublicPaymentChannel> = ui
        .channels
        .iter()
        .map(|c| {
            let gateway_on = gateway.gateway_ready_for(&c.id);
            let methods = if c.id == "allinpay" {
                c.allinpay_methods()
            } else {
                Vec::new()
            };
            let lakala_methods = if c.id == "lakala" {
                c.lakala_methods()
            } else {
                Vec::new()
            };
            let lakala_supported_logos = if c.id == "lakala" && gateway_on && c.enabled {
                c.lakala_supported_logos
                    .clone()
                    .filter(|logos| !logos.is_empty())
                    .unwrap_or_else(|| vec!["wechat".to_string(), "alipay".to_string()])
            } else {
                Vec::new()
            };
            let channel_on = if c.id == "allinpay" {
                c.enabled && !methods.is_empty()
            } else if c.id == "lakala" {
                c.enabled
            } else {
                c.enabled
            };
            PublicPaymentChannel {
                id: c.id.clone(),
                sort_order: c.sort_order,
                enabled: channel_on && gateway_on,
                display_name: c.normalized_display(),
                display_name_en: c.normalized_display_en(),
                subtitle: c.normalized_subtitle(),
                subtitle_en: c.normalized_subtitle_en(),
                logo_url: c.normalized_logo_url(),
                amount_color: c.amount_color.clone(),
                allinpay_methods: if c.id == "allinpay" && gateway_on && c.enabled {
                    methods
                } else {
                    Vec::new()
                },
                lakala_methods: if c.id == "lakala" && gateway_on && c.enabled {
                    lakala_methods
                } else {
                    Vec::new()
                },
                lakala_show_sub_channels: if c.id == "lakala" {
                    c.lakala_show_sub_channels
                } else {
                    false
                },
                lakala_show_parent: c.id != "lakala" || c.lakala_show_parent,
                lakala_supported_logos,
                antom_show_sub_channels: c.id == "antom" && c.antom_show_sub_channels,
                antom_show_parent: c.id != "antom" || c.antom_show_parent,
                recharge_limit_enabled: c.recharge_limit_enabled,
                min_recharge_amount: c.min_recharge_amount,
                max_recharge_amount: c.max_recharge_amount,
                fee_percent: c.effective_fee_percent(),
                ..Default::default()
            }
        })
        .collect();
    list.sort_by(|a, b| {
        b.sort_order
            .cmp(&a.sort_order)
            .then_with(|| a.id.cmp(&b.id))
    });
    list
}

/// 从公开渠道列表推导兼容旧字段的 PublicPaymentStatus
pub fn public_payment_status_from_channels(
    channels: &[PublicPaymentChannel],
) -> PublicPaymentStatus {
    let on = |id: &str| channels.iter().any(|c| c.id == id && c.enabled);
    PublicPaymentStatus {
        wechat_enabled: on("wechat"),
        alipay_enabled: on("alipay"),
        stripe_enabled: on("stripe"),
        hyperbc_enabled: on("hyperbc"),
        allinpay_enabled: on("allinpay"),
        lakala_enabled: on("lakala"),
    }
}

/// 查询某下单 payment_method 在 UI 配置中是否允许
///
/// - 普通渠道：对应 id 的 enabled
/// - 通联子渠道：优先读聚合渠道 `allinpay` 的子开关；兼容旧版拆分 id
/// - 拉卡拉子渠道：优先读聚合渠道 `lakala` 的子开关；兼容旧版拆分 id
/// - 配置完全缺失时默认 true（由网关 enabled 兜底，兼容未迁移数据）
pub fn is_payment_channel_ui_enabled(ui: &PaymentChannelsUiSettings, channel_id: &str) -> bool {
    if channel_id == "allinpay_wechat" || channel_id == "allinpay_alipay" {
        if let Some(c) = ui.channels.iter().find(|c| c.id == "allinpay") {
            return c.enabled
                && if channel_id == "allinpay_wechat" {
                    c.allinpay_wechat_enabled
                } else {
                    c.allinpay_alipay_enabled
                };
        }
        // 兼容尚未迁移的拆分配置
        if let Some(c) = ui.channels.iter().find(|c| c.id == channel_id) {
            return c.enabled;
        }
        return true;
    }
    if channel_id == "lakala" || channel_id.starts_with("lakala_") {
        if let Some(c) = ui.channels.iter().find(|c| c.id == "lakala") {
            if !c.enabled {
                return false;
            }
            if channel_id == "lakala" {
                return true;
            }
            let sub_key = channel_id.strip_prefix("lakala_").unwrap_or("");
            if let Some(ref logos) = c.lakala_supported_logos {
                if !logos.iter().any(|l| l == sub_key) {
                    return false;
                }
            } else if sub_key != "wechat" && sub_key != "alipay" {
                return false;
            }
            return true;
        }
        if let Some(c) = ui.channels.iter().find(|c| c.id == channel_id) {
            return c.enabled;
        }
        return true;
    }

    ui.channels
        .iter()
        .find(|c| c.id == channel_id)
        .map(|c| c.enabled)
        .unwrap_or(true)
}

fn recharge_limit_or_zero(v: f64) -> f64 {
    if v.is_finite() && v > 0.0 {
        v
    } else {
        0.0
    }
}

/// 钱包充值生效的最小/最大金额（站点默认货币）。
///
/// 渠道 `recharge_limit_enabled` 时用该渠道的一对数值，否则用全局通用充值设置。
/// 通联子渠道 `allinpay_wechat` / `allinpay_alipay` 共用 `allinpay`。
/// 拉卡拉子渠道 `lakala_wechat` / `lakala_alipay` 共用 `lakala`。
/// 返回值中 0 表示该侧不限制。
pub fn effective_recharge_amount_limits(
    ui: &PaymentChannelsUiSettings,
    payment_method: &str,
    global_min: f64,
    global_max: f64,
) -> (f64, f64) {
    let ui_id = if payment_method.starts_with("allinpay_") {
        "allinpay"
    } else if payment_method.starts_with("lakala_") {
        "lakala"
    } else {
        payment_method
    };
    let (min, max) = ui
        .channels
        .iter()
        .find(|c| c.id == ui_id)
        .filter(|c| c.recharge_limit_enabled)
        .map(|c| (c.min_recharge_amount, c.max_recharge_amount))
        .unwrap_or((global_min, global_max));
    (recharge_limit_or_zero(min), recharge_limit_or_zero(max))
}

/// 单独限额开启时，两侧都大于 0 则最小不能大于最大；手续费开启时百分比须在 (0, 50]
pub fn validate_channel_recharge_limits(channels: &[PaymentChannelUiItem]) -> Result<(), String> {
    for c in channels {
        if c.fee_enabled
            && !(c.fee_percent.is_finite() && c.fee_percent > 0.0 && c.fee_percent <= 50.0)
        {
            return Err(format!("渠道 {} 的手续费百分比须大于 0 且不超过 50", c.id));
        }
        if !c.recharge_limit_enabled {
            continue;
        }
        let min = c.min_recharge_amount;
        let max = c.max_recharge_amount;
        if !min.is_finite() || !max.is_finite() || min < 0.0 || max < 0.0 {
            return Err("充值金额限制不能为负数".to_string());
        }
        if min > 0.0 && max > 0.0 && min > max {
            return Err(format!(
                "渠道 {} 的最小充值金额不能大于最大充值金额",
                c.id
            ));
        }
    }
    Ok(())
}

/// 谷歌 OAuth 2.0 设置
#[derive(Debug, Serialize, Deserialize, Clone, Default)]
pub struct GoogleOAuthSettings {
    /// Google OAuth Client ID
    #[serde(default)]
    pub client_id: String,
    /// Google OAuth Client Secret
    #[serde(default, deserialize_with = "crate::auth::upstream_crypto::de_decrypt_secret")]
    pub client_secret: String,
}

/// 微信开放平台授权登录设置
#[derive(Debug, Serialize, Deserialize, Clone, Default)]
pub struct WechatOAuthSettings {
    /// 网站应用 AppId
    #[serde(default)]
    pub app_id: String,
    /// 网站应用密钥 AppSecret
    #[serde(default, deserialize_with = "crate::auth::upstream_crypto::de_decrypt_secret")]
    pub app_secret: String,
    /// 微信开放平台审核绑定的授权回调域名（如 old.com 或 https://old.com），用于多域名免审中继；留空则跟随当前域名
    #[serde(default)]
    pub callback_domain: String,
}

/// 低余额在途档位：系统钱包余额低于 max_available 时限制未完成任务路数；max_available=None 表示其余
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct InflightTier {
    #[serde(default)]
    pub max_available: Option<f64>,
    /// 最大未完成任务路数；**0 = 不限制**
    #[serde(default)]
    pub max_inflight: i64,
}

fn default_inflight_tiers() -> Vec<InflightTier> {
    vec![
        InflightTier {
            max_available: Some(20.0),
            max_inflight: 1,
        },
        InflightTier {
            max_available: Some(50.0),
            max_inflight: 3,
        },
    ]
}

/// 单类别：开关 + 档位
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct InflightCategoryLimit {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "default_inflight_tiers")]
    pub tiers: Vec<InflightTier>,
}

impl Default for InflightCategoryLimit {
    fn default() -> Self {
        Self {
            enabled: false,
            tiers: default_inflight_tiers(),
        }
    }
}

impl InflightCategoryLimit {
    pub fn prepared(mut self) -> Self {
        if self.tiers.is_empty() {
            self.tiers = default_inflight_tiers();
        }
        for t in &mut self.tiers {
            t.max_available = t
                .max_available
                .filter(|v| v.is_finite())
                .map(|v| v.max(0.0));
            t.max_inflight = t.max_inflight.max(0);
        }
        self.tiers
            .sort_by(|a, b| match (a.max_available, b.max_available) {
                (Some(x), Some(y)) => x.partial_cmp(&y).unwrap_or(std::cmp::Ordering::Equal),
                (Some(_), None) => std::cmp::Ordering::Less,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                (None, None) => std::cmp::Ordering::Equal,
            });
        self
    }

    pub fn max_inflight(&self, available: f64) -> Option<i64> {
        if !self.enabled {
            return None;
        }
        for t in &self.tiers {
            let hit = t.max_available.map(|lim| available < lim).unwrap_or(true);
            if hit {
                return (t.max_inflight > 0).then_some(t.max_inflight);
            }
        }
        None
    }
}

/// 在途限制类别（配置与 SQL 条件同一映射）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InflightCat {
    Video,
    Image,
    ThreeD,
    Chat,
    Other,
}

impl InflightCat {
    #[inline]
    pub fn of(action_type: &str) -> Self {
        match action_type {
            "视频" | "媒体工具" => Self::Video,
            "图片" => Self::Image,
            "3D" => Self::ThreeD,
            "聊天" => Self::Chat,
            _ => Self::Other,
        }
    }

    #[inline]
    pub fn count_sql(self) -> &'static str {
        match self {
            Self::Video => "AND action_type = ANY(ARRAY['视频','媒体工具'])",
            Self::Image => "AND action_type = '图片'",
            Self::ThreeD => "AND action_type = '3D'",
            Self::Chat => "AND action_type = '聊天'",
            Self::Other => {
                "AND COALESCE(action_type, '') NOT IN ('视频','媒体工具','图片','3D','聊天')"
            }
        }
    }
}

/// 视频 / 图片 / 3D / 聊天 / 其它
#[derive(Debug, Serialize, Deserialize, Clone, Default)]
pub struct InflightLimits {
    #[serde(default)]
    pub video: InflightCategoryLimit,
    #[serde(default)]
    pub image: InflightCategoryLimit,
    #[serde(default)]
    pub threed: InflightCategoryLimit,
    #[serde(default)]
    pub chat: InflightCategoryLimit,
    #[serde(default)]
    pub other: InflightCategoryLimit,
}

impl InflightLimits {
    fn prepared(mut self) -> Self {
        self.video = self.video.prepared();
        self.image = self.image.prepared();
        self.threed = self.threed.prepared();
        self.chat = self.chat.prepared();
        self.other = self.other.prepared();
        self
    }

    #[inline]
    pub fn get(&self, cat: InflightCat) -> &InflightCategoryLimit {
        match cat {
            InflightCat::Video => &self.video,
            InflightCat::Image => &self.image,
            InflightCat::ThreeD => &self.threed,
            InflightCat::Chat => &self.chat,
            InflightCat::Other => &self.other,
        }
    }
}

/// Relay 网关设置（管理端；不进公开接口）
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct RelaySettings {
    /// 手动轮询是否打上游。关：优先 logs，无缓存再兜底；后台自动轮询不受影响。
    #[serde(default = "default_true")]
    pub manual_poll_upstream: bool,
    /// 后台 TaskPoller 周期（秒）；过短增上游压力，过长延迟结案/退费。默认 30，有效范围 5–300；缺省/0 按 30。
    #[serde(default)]
    pub poll_tick_secs: u64,
    /// 后台异步任务最大轮询兜底退费时长（小时）；默认 24，有效范围 4–72；缺省/0 按 24。
    #[serde(default)]
    pub poll_timeout_hours: u64,
    /// 按类别的低余额在途限制
    #[serde(default)]
    pub inflight_limits: InflightLimits,
    /// 模型调用调试日志：开则常规调用与轮询过程输出到控制台；关则仅输出未落库的异常告警
    #[serde(default)]
    pub enable_debug_log: bool,
    /// 流式空闲超时（聊天 / 图片分设）
    #[serde(default)]
    pub stream_idle: StreamIdleTimeouts,
    /// 旧字段只读兼容；写入跳过
    #[serde(default, skip_serializing)]
    pub video_inflight_enabled: bool,
    #[serde(default, skip_serializing)]
    pub video_inflight_tiers: Vec<InflightTier>,
}

impl RelaySettings {
    /// 入缓存 / 出管理端前：旧配置迁入；空档补默认；轮询周期钳制
    pub fn prepared(mut self) -> Self {
        self.poll_tick_secs = match self.poll_tick_secs {
            0 => 30,
            n => n.clamp(5, 300),
        };
        self.poll_timeout_hours = match self.poll_timeout_hours {
            0 => 24,
            n => n.clamp(4, 72),
        };
        // 旧单一开关曾覆盖全部模型 → 各类同档全开
        if self.video_inflight_enabled
            && !self.inflight_limits.video.enabled
            && !self.inflight_limits.image.enabled
            && !self.inflight_limits.threed.enabled
            && !self.inflight_limits.chat.enabled
            && !self.inflight_limits.other.enabled
        {
            let tiers = if self.video_inflight_tiers.is_empty() {
                default_inflight_tiers()
            } else {
                std::mem::take(&mut self.video_inflight_tiers)
            };
            for cat in [
                &mut self.inflight_limits.video,
                &mut self.inflight_limits.image,
                &mut self.inflight_limits.threed,
                &mut self.inflight_limits.chat,
                &mut self.inflight_limits.other,
            ] {
                cat.enabled = true;
                cat.tiers = tiers.clone();
            }
        }
        self.video_inflight_enabled = false;
        self.video_inflight_tiers.clear();
        self.inflight_limits = self.inflight_limits.prepared();
        self.stream_idle = self.stream_idle.prepared();
        self
    }
}

/// 流式空闲超时（秒）：上游连续无任何字节超过该值即结束本流（按已收内容结算，零输出全额退款）。
/// 缺省 900 对齐 nginx `proxy_read_timeout`（现网空闲超 900s 的流本就会被切断）；0 = 关闭；有效 60–3600。
#[derive(Debug, Serialize, Deserialize, Clone, Default)]
pub struct StreamIdleTimeouts {
    #[serde(default)]
    pub chat_secs: Option<i64>,
    #[serde(default)]
    pub image_secs: Option<i64>,
}

impl StreamIdleTimeouts {
    const DEFAULT_SECS: i64 = 900;
    /// 关闭时的等效时长（不设上限，与改造前行为一致）
    const OFF: std::time::Duration = std::time::Duration::from_secs(365 * 86400);

    fn prepared(self) -> Self {
        let clamp = |v: Option<i64>| v.map(|n| if n <= 0 { 0 } else { n.clamp(60, 3600) });
        Self {
            chat_secs: clamp(self.chat_secs),
            image_secs: clamp(self.image_secs),
        }
    }

    fn duration(v: Option<i64>) -> std::time::Duration {
        match v.unwrap_or(Self::DEFAULT_SECS) {
            0 => Self::OFF,
            n => std::time::Duration::from_secs(n as u64),
        }
    }

    #[inline]
    pub fn chat(&self) -> std::time::Duration {
        Self::duration(self.chat_secs)
    }

    #[inline]
    pub fn image(&self) -> std::time::Duration {
        Self::duration(self.image_secs)
    }
}

impl Default for RelaySettings {
    fn default() -> Self {
        Self {
            manual_poll_upstream: true,
            poll_tick_secs: 30,
            poll_timeout_hours: 24,
            inflight_limits: InflightLimits::default(),
            enable_debug_log: false,
            stream_idle: StreamIdleTimeouts::default(),
            video_inflight_enabled: false,
            video_inflight_tiers: Vec::new(),
        }
    }
}

/// 单个绑定的对象存储实例配置（同厂商可绑定多个，如多个火山 TOS / 多个腾讯云 COS）
#[derive(Debug, Serialize, Deserialize, Clone, Default, PartialEq, Eq)]
pub struct StorageProfile {
    /// 唯一标识（如 `tos_xxx` / `cos_xxx`；旧版扁平配置懒迁移固定为 `legacy_tos` / `legacy_cos`）
    #[serde(default)]
    pub id: String,
    /// 自定义名称/备注（如「火山北京主桶」「腾讯香港备桶」；为空时展示厂商名 + 存储桶）
    #[serde(default)]
    pub name: String,
    /// 存储服务商标识：`"tos"` | `"cos"`
    #[serde(default = "default_storage_provider")]
    pub provider: String,
    /// 访问密钥 ID（TOS 为 Access Key，COS 为 SecretId）
    #[serde(default)]
    pub access_key: String,
    /// 访问密钥 Secret（TOS 为 Secret Key，COS 为 SecretKey）
    #[serde(default, deserialize_with = "crate::auth::upstream_crypto::de_decrypt_secret")]
    pub secret_key: String,
    /// 网络请求地址（Endpoint）
    #[serde(default)]
    pub endpoint: String,
    /// 数据地域（Region）
    #[serde(default)]
    pub region: String,
    /// 存储桶名称（Bucket）
    #[serde(default)]
    pub bucket: String,
    /// 路径前缀（选填）
    #[serde(default)]
    pub path_prefix: String,
    /// 自定义域名 / CDN（选填）
    #[serde(default)]
    pub custom_domain: String,
}

impl StorageProfile {
    pub fn normalized_provider(&self) -> &'static str {
        crate::services::object_store::StoreKind::parse(&self.provider).as_str()
    }

    pub fn is_complete(&self) -> bool {
        if self.access_key.trim().is_empty()
            || self.secret_key.trim().is_empty()
            || self.endpoint.trim().is_empty()
        {
            return false;
        }
        let raw = self.provider.trim();
        let Some(kind) = crate::services::object_store::StoreKind::try_parse(if raw.is_empty() {
            "tos"
        } else {
            raw
        }) else {
            return false;
        };
        let spec = kind.spec();
        let bucket = self.bucket.trim();
        let bucket_ok = if spec.numeric_bucket {
            bucket.parse::<u64>().is_ok_and(|id| id > 0)
        } else {
            !bucket.is_empty()
        };
        bucket_ok && (spec.region_optional || !self.region.trim().is_empty())
    }

    pub fn display_name(&self) -> String {
        let name = self.name.trim();
        if !name.is_empty() {
            return name.to_string();
        }
        let raw_p = self.provider.trim();
        let vendor = crate::services::object_store::StoreKind::try_parse(raw_p)
            .map(|k| k.spec().display_name)
            .unwrap_or(if raw_p.is_empty() { "TOS" } else { raw_p });
        let bucket = self.bucket.trim();
        if bucket.is_empty() {
            vendor.to_string()
        } else {
            format!("{vendor} · {bucket}")
        }
    }

    /// 去除首尾空白并规范化已知厂商与旧版 TOS 国际版 `bp-` 地域前缀（未编译/未知厂商保持原值不误改写为 `tos`）
    pub fn normalize(&mut self) {
        self.id = self.id.trim().to_string();
        self.name = self.name.trim().to_string();
        let raw_p = self.provider.trim();
        self.provider = if raw_p.is_empty() {
            "tos".to_string()
        } else if let Some(kind) = crate::services::object_store::StoreKind::try_parse(raw_p) {
            kind.as_str().to_string()
        } else {
            raw_p.to_ascii_lowercase()
        };
        self.access_key = self.access_key.trim().to_string();
        self.secret_key = self.secret_key.trim().to_string();
        self.endpoint = self.endpoint.trim().to_string();
        self.region = self.region.trim().to_string();
        if self.provider == "tos" {
            if let Some(stripped) = self.region.strip_prefix("bp-") {
                self.region = stripped.to_string();
            }
        }
        self.bucket = self.bucket.trim().to_string();
        self.path_prefix = self.path_prefix.trim().to_string();
        self.custom_domain = self.custom_domain.trim().to_string();
    }
}

/// 站点对象存储配置（支持列表模式绑定多个同/跨厂商对象存储并指定默认项；不含日志清理）
/// 保留旧版扁平字段用于老库无缝懒迁移与热更新窗口期向后兼容，保存时自动同步镜像。
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct StorageSettings {
    /// 站点默认使用的对象存储配置 ID（匹配 `profiles[].id`）；空或 `"none"` 表示停用站点对象存储
    #[serde(default)]
    pub default_profile_id: String,
    /// 已绑定的对象存储列表（支持同厂商多个，如多个火山 TOS、多个腾讯云 COS）
    #[serde(default)]
    pub profiles: Vec<StorageProfile>,
    #[serde(default = "default_storage_provider")]
    pub default_provider: String,
    #[serde(default)]
    pub tos_access_key: String,
    #[serde(default, deserialize_with = "crate::auth::upstream_crypto::de_decrypt_secret")]
    pub tos_secret_key: String,
    #[serde(default)]
    pub tos_endpoint: String,
    #[serde(default)]
    pub tos_region: String,
    #[serde(default)]
    pub tos_bucket: String,
    #[serde(default)]
    pub tos_path_prefix: String,
    #[serde(default)]
    pub tos_custom_domain: String,
    #[serde(default)]
    pub cos_secret_id: String,
    #[serde(default, deserialize_with = "crate::auth::upstream_crypto::de_decrypt_secret")]
    pub cos_secret_key: String,
    #[serde(default)]
    pub cos_endpoint: String,
    #[serde(default)]
    pub cos_region: String,
    #[serde(default)]
    pub cos_bucket: String,
    #[serde(default)]
    pub cos_path_prefix: String,
    #[serde(default)]
    pub cos_custom_domain: String,
}

impl Default for StorageSettings {
    fn default() -> Self {
        Self {
            default_profile_id: String::new(),
            profiles: Vec::new(),
            default_provider: "none".to_string(),
            tos_access_key: String::new(),
            tos_secret_key: String::new(),
            tos_endpoint: String::new(),
            tos_region: String::new(),
            tos_bucket: String::new(),
            tos_path_prefix: String::new(),
            tos_custom_domain: String::new(),
            cos_secret_id: String::new(),
            cos_secret_key: String::new(),
            cos_endpoint: String::new(),
            cos_region: String::new(),
            cos_bucket: String::new(),
            cos_path_prefix: String::new(),
            cos_custom_domain: String::new(),
        }
    }
}

impl StorageSettings {
    pub fn has_legacy_tos(&self) -> bool {
        [
            &self.tos_access_key,
            &self.tos_secret_key,
            &self.tos_endpoint,
            &self.tos_region,
            &self.tos_bucket,
            &self.tos_path_prefix,
            &self.tos_custom_domain,
        ]
        .iter()
        .any(|s| !s.trim().is_empty())
    }

    pub fn has_legacy_cos(&self) -> bool {
        [
            &self.cos_secret_id,
            &self.cos_secret_key,
            &self.cos_endpoint,
            &self.cos_region,
            &self.cos_bucket,
            &self.cos_path_prefix,
            &self.cos_custom_domain,
        ]
        .iter()
        .any(|s| !s.trim().is_empty())
    }

    /// 懒迁移旧版扁平 TOS/COS 字段到 `profiles` 列表，并校准 `default_profile_id`
    pub fn ensure_legacy_migrated(&mut self) {
        if self.profiles.is_empty() {
            if self.has_legacy_tos() {
                let mut p = StorageProfile {
                    id: "legacy_tos".to_string(),
                    name: "火山引擎 TOS".to_string(),
                    provider: "tos".to_string(),
                    access_key: self.tos_access_key.clone(),
                    secret_key: self.tos_secret_key.clone(),
                    endpoint: self.tos_endpoint.clone(),
                    region: self.tos_region.clone(),
                    bucket: self.tos_bucket.clone(),
                    path_prefix: self.tos_path_prefix.clone(),
                    custom_domain: self.tos_custom_domain.clone(),
                };
                p.normalize();
                self.profiles.push(p);
            }
            if self.has_legacy_cos() {
                let mut p = StorageProfile {
                    id: "legacy_cos".to_string(),
                    name: "腾讯云 COS".to_string(),
                    provider: "cos".to_string(),
                    access_key: self.cos_secret_id.clone(),
                    secret_key: self.cos_secret_key.clone(),
                    endpoint: self.cos_endpoint.clone(),
                    region: self.cos_region.clone(),
                    bucket: self.cos_bucket.clone(),
                    path_prefix: self.cos_path_prefix.clone(),
                    custom_domain: self.cos_custom_domain.clone(),
                };
                p.normalize();
                self.profiles.push(p);
            }
            if !self.profiles.is_empty() && self.default_profile_id.trim().is_empty() {
                let def = self.default_provider.trim().to_ascii_lowercase();
                if def == "none" {
                    self.default_profile_id.clear();
                } else if def == "cos" {
                    if self.profiles.iter().any(|p| p.id == "legacy_cos") {
                        self.default_profile_id = "legacy_cos".to_string();
                    }
                } else if self.profiles.iter().any(|p| p.id == "legacy_tos") {
                    self.default_profile_id = "legacy_tos".to_string();
                }
            }
        } else {
            for p in &mut self.profiles {
                p.normalize();
            }
        }

        let def_id = self.default_profile_id.trim();
        if def_id.is_empty()
            || def_id.eq_ignore_ascii_case("none")
            || !self.profiles.iter().any(|p| p.id == def_id)
        {
            self.default_profile_id.clear();
        } else if def_id.len() != self.default_profile_id.len() {
            self.default_profile_id = def_id.to_string();
        }
    }

    /// 将当前列表与默认项同步镜像到旧版扁平字段（无项时自动清空旧字段，防止删光后复活）
    pub fn sync_legacy_mirrors(&mut self) {
        let def_id = self.default_profile_id.trim().to_string();
        if def_id.is_empty()
            || def_id.eq_ignore_ascii_case("none")
            || !self.profiles.iter().any(|p| p.id == def_id)
        {
            self.default_profile_id.clear();
        } else {
            self.default_profile_id = def_id;
        }

        self.default_provider = self
            .default_profile()
            .map(|p| p.normalized_provider().to_string())
            .unwrap_or_else(|| "none".to_string());

        let (tos_mirror, cos_mirror) = {
            let pick_mirror = |vendor: &str| -> Option<StorageProfile> {
                if let Some(def) = self
                    .default_profile()
                    .filter(|p| p.normalized_provider() == vendor && p.is_complete())
                {
                    return Some(def.clone());
                }
                self.profiles
                    .iter()
                    .find(|p| p.normalized_provider() == vendor && p.is_complete())
                    .or_else(|| {
                        self.profiles
                            .iter()
                            .find(|p| p.normalized_provider() == vendor)
                    })
                    .cloned()
            };
            (pick_mirror("tos"), pick_mirror("cos"))
        };

        if let Some(tos) = tos_mirror {
            self.tos_access_key = tos.access_key;
            self.tos_secret_key = tos.secret_key;
            self.tos_endpoint = tos.endpoint;
            self.tos_region = tos.region;
            self.tos_bucket = tos.bucket;
            self.tos_path_prefix = tos.path_prefix;
            self.tos_custom_domain = tos.custom_domain;
        } else {
            self.tos_access_key.clear();
            self.tos_secret_key.clear();
            self.tos_endpoint.clear();
            self.tos_region.clear();
            self.tos_bucket.clear();
            self.tos_path_prefix.clear();
            self.tos_custom_domain.clear();
        }

        if let Some(cos) = cos_mirror {
            self.cos_secret_id = cos.access_key;
            self.cos_secret_key = cos.secret_key;
            self.cos_endpoint = cos.endpoint;
            self.cos_region = cos.region;
            self.cos_bucket = cos.bucket;
            self.cos_path_prefix = cos.path_prefix;
            self.cos_custom_domain = cos.custom_domain;
        } else {
            self.cos_secret_id.clear();
            self.cos_secret_key.clear();
            self.cos_endpoint.clear();
            self.cos_region.clear();
            self.cos_bucket.clear();
            self.cos_path_prefix.clear();
            self.cos_custom_domain.clear();
        }
    }

    pub fn default_profile(&self) -> Option<&StorageProfile> {
        let id = self.default_profile_id.trim();
        if id.is_empty() || id.eq_ignore_ascii_case("none") {
            return None;
        }
        self.find_profile(id)
    }

    pub fn find_profile(&self, id: &str) -> Option<&StorageProfile> {
        let key = id.trim();
        if key.is_empty() {
            return None;
        }
        self.profiles
            .iter()
            .find(|p| p.id == key)
            .or_else(|| self.profiles.iter().find(|p| p.id.eq_ignore_ascii_case(key)))
    }

    /// 零拷贝优先返回有效配置：若仍是未迁移的旧扁平结构则按需克隆迁移
    pub fn effective(&self) -> std::borrow::Cow<'_, Self> {
        if self.profiles.is_empty() && (self.has_legacy_tos() || self.has_legacy_cos()) {
            let mut migrated = self.clone();
            migrated.ensure_legacy_migrated();
            std::borrow::Cow::Owned(migrated)
        } else {
            std::borrow::Cow::Borrowed(self)
        }
    }
}

fn default_storage_provider() -> String {
    "tos".to_string()
}

/// 日志清理与运维调度设置（与对象存储解耦；旧数据曾写在 storage_settings）
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct LogCleanupSettings {
    /// 使用日志详情保留天数，超期自动清理请求/响应内容，0=永不清理
    #[serde(default = "default_log_retention_days")]
    pub log_retention_days: i64,
    /// 使用日志行保留天数：超期行迁入 logs_archive 并从热表删除；默认 60 天，0=永不归档
    #[serde(default = "default_log_row_retention_days")]
    pub log_row_retention_days: i64,
    /// 错误日志保留天数：非 200 状态码错误记录；0=永不清理（默认）
    #[serde(default = "default_error_log_retention_days")]
    pub error_log_retention_days: i64,

    // ===== 5 项重型/核心定时任务错峰执行时间配置（时:分）=====
    /// 1. 每日用量增量统计触发时间（时 0~23，默认 1）
    #[serde(default = "default_daily_stats_hour")]
    pub daily_stats_hour: u32,
    /// 1. 每日用量增量统计触发时间（分 0~59，默认 0）
    #[serde(default)]
    pub daily_stats_minute: u32,

    /// 2. 日志详情大字段清理触发时间（时 0~23，默认 2）
    #[serde(default = "default_clean_hour")]
    pub clean_hour: u32,
    /// 2. 日志详情大字段清理触发时间（分 0~59，默认 30）
    #[serde(default = "default_clean_minute")]
    pub clean_minute: u32,

    /// 3. 日志行冷归档触发时间（时 0~23，默认 3）
    #[serde(default = "default_archive_hour")]
    pub archive_hour: u32,
    /// 3. 日志行冷归档触发时间（分 0~59，默认 30）
    #[serde(default = "default_archive_minute")]
    pub archive_minute: u32,

    /// 4. 错误日志清理触发时间（时 0~23，默认 4）
    #[serde(default = "default_error_clean_hour")]
    pub error_clean_hour: u32,
    /// 4. 错误日志清理触发时间（分 0~59，默认 0）
    #[serde(default)]
    pub error_clean_minute: u32,

    /// 5. 临时存储与插件日志清理触发时间（时 0~23，默认 4）
    #[serde(default = "default_storage_clean_hour")]
    pub storage_clean_hour: u32,
    /// 5. 临时存储与插件日志清理触发时间（分 0~59，默认 30）
    #[serde(default = "default_storage_clean_minute")]
    pub storage_clean_minute: u32,

    // --- 向下兼容旧字段 ---
    /// 每日系统维护总触发时间（时 0~23，默认 3）
    #[serde(default = "default_maintenance_hour")]
    pub maintenance_hour: u32,
    /// 每日系统维护总触发时间（分 0~59，默认 0）
    #[serde(default)]
    pub maintenance_minute: u32,
}

impl Default for LogCleanupSettings {
    fn default() -> Self {
        Self {
            log_retention_days: default_log_retention_days(),
            log_row_retention_days: default_log_row_retention_days(),
            error_log_retention_days: default_error_log_retention_days(),
            daily_stats_hour: default_daily_stats_hour(),
            daily_stats_minute: 0,
            clean_hour: default_clean_hour(),
            clean_minute: default_clean_minute(),
            archive_hour: default_archive_hour(),
            archive_minute: default_archive_minute(),
            error_clean_hour: default_error_clean_hour(),
            error_clean_minute: 0,
            storage_clean_hour: default_storage_clean_hour(),
            storage_clean_minute: default_storage_clean_minute(),
            maintenance_hour: default_maintenance_hour(),
            maintenance_minute: 0,
        }
    }
}

impl LogCleanupSettings {
    pub fn from_legacy_storage_json(v: &serde_json::Value) -> Self {
        let mut s = Self::default();
        if let Some(n) = v.get("log_retention_days").and_then(|x| x.as_i64()) {
            s.log_retention_days = n;
        }
        if let Some(n) = v
            .get("log_row_retention_days")
            .and_then(|x| x.as_i64())
            .filter(|&n| n > 0)
        {
            s.log_row_retention_days = n;
        }
        if let Some(n) = v.get("error_log_retention_days").and_then(|x| x.as_i64()) {
            s.error_log_retention_days = n;
        }
        s
    }

    /// 严格防越界兜底的每日用量统计执行时间 (时 0..=23, 分 0..=59)
    pub fn safe_daily_stats_hm(&self) -> (u32, u32) {
        (self.daily_stats_hour % 24, self.daily_stats_minute % 60)
    }

    /// 严格防越界兜底的日志详情大字段清理执行时间 (时 0..=23, 分 0..=59)
    pub fn safe_clean_hm(&self) -> (u32, u32) {
        (self.clean_hour % 24, self.clean_minute % 60)
    }

    /// 严格防越界兜底的日志行冷归档执行时间 (时 0..=23, 分 0..=59)
    pub fn safe_archive_hm(&self) -> (u32, u32) {
        (self.archive_hour % 24, self.archive_minute % 60)
    }

    /// 严格防越界兜底的超期错误日志清理执行时间 (时 0..=23, 分 0..=59)
    pub fn safe_error_clean_hm(&self) -> (u32, u32) {
        (self.error_clean_hour % 24, self.error_clean_minute % 60)
    }

    /// 严格防越界兜底的临时存储与插件日志清理执行时间 (时 0..=23, 分 0..=59)
    pub fn safe_storage_clean_hm(&self) -> (u32, u32) {
        (self.storage_clean_hour % 24, self.storage_clean_minute % 60)
    }
}

fn default_log_retention_days() -> i64 {
    30
}

fn default_log_row_retention_days() -> i64 {
    60
}

fn default_error_log_retention_days() -> i64 {
    0
}

fn default_daily_stats_hour() -> u32 {
    1
}

fn default_clean_hour() -> u32 {
    2
}

fn default_clean_minute() -> u32 {
    30
}

fn default_archive_hour() -> u32 {
    3
}

fn default_archive_minute() -> u32 {
    30
}

fn default_error_clean_hour() -> u32 {
    4
}

fn default_storage_clean_hour() -> u32 {
    4
}

fn default_storage_clean_minute() -> u32 {
    30
}

fn default_maintenance_hour() -> u32 {
    3
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct MenuItemConfig {
    #[serde(default)]
    pub key: String,
    #[serde(default)]
    pub label_zh: String,
    #[serde(default)]
    pub label_en: String,
    #[serde(default)]
    pub icon: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub sort_order: i64,
    #[serde(default = "default_all_levels")]
    pub allowed_levels: String,
}

fn default_all_levels() -> String {
    "all".to_string()
}

#[derive(Debug, Serialize, Deserialize, Clone, Default)]
pub struct MenuConfigSettings {
    #[serde(default)]
    pub items: Vec<MenuItemConfig>,
}

/// 单个群机器人平台的启用状态（列表顺序即前端展示排列顺序）
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Eq)]
pub struct BotPlatformItem {
    /// 平台标识：feishu | wecom | dingtalk | slack | discord | telegram
    pub platform: String,
    /// 是否向用户端开放该机器人平台
    #[serde(default = "default_true_notif")]
    pub enabled: bool,
}

pub const ALL_BOT_PLATFORMS: &[&str] = &[
    "feishu", "wecom", "dingtalk", "slack", "discord", "telegram",
];

pub fn default_bot_platforms() -> Vec<BotPlatformItem> {
    ALL_BOT_PLATFORMS
        .iter()
        .map(|&p| BotPlatformItem {
            platform: p.to_string(),
            enabled: true,
        })
        .collect()
}

pub fn normalize_bot_platforms(raw: &[BotPlatformItem]) -> Vec<BotPlatformItem> {
    let mut out = Vec::with_capacity(ALL_BOT_PLATFORMS.len());
    for item in raw {
        let p = item.platform.trim().to_ascii_lowercase();
        if ALL_BOT_PLATFORMS.contains(&p.as_str())
            && !out.iter().any(|existing: &BotPlatformItem| existing.platform == p)
        {
            out.push(BotPlatformItem {
                platform: p,
                enabled: item.enabled,
            });
        }
    }
    for &p in ALL_BOT_PLATFORMS {
        if !out.iter().any(|existing| existing.platform == p) {
            out.push(BotPlatformItem {
                platform: p.to_string(),
                enabled: true,
            });
        }
    }
    out
}

/// 提示通知设置
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct NotificationSettings {
    #[serde(default)]
    pub site_notification_enabled: bool,
    /// 是否向用户开放短信余额提醒订阅
    #[serde(default)]
    pub sms_balance_notification: bool,
    /// 是否向用户开放邮件余额提醒订阅
    #[serde(default)]
    pub email_balance_notification: bool,
    /// 是否向用户开放机器人（飞书/企微/钉钉/Slack/Discord/Telegram）余额提醒订阅
    #[serde(default)]
    pub bot_balance_notification: bool,
    /// 是否向用户开放机器人定时账单消耗汇总订阅（每日/每周/每月）
    #[serde(default)]
    pub bot_billing_digest_enabled: bool,
    /// 机器人平台开关与展示排序配置
    #[serde(default = "default_bot_platforms")]
    pub bot_platforms: Vec<BotPlatformItem>,
    /// 是否向用户开放站内 Web 通知订阅
    #[serde(default = "default_true_notif")]
    pub web_notification_enabled: bool,
    /// 是否向用户开放浏览器 Push 订阅
    #[serde(default = "default_true_notif")]
    pub push_notification_enabled: bool,
    /// 是否向用户开放勿扰模式
    #[serde(default = "default_true_notif")]
    pub do_not_disturb_enabled: bool,
    #[serde(default = "default_low_balance_threshold")]
    pub low_balance_threshold: f64,
    /// 余额不足提醒邮件主题（支持 {{site_name}} {{balance}} {{threshold}}）
    #[serde(default = "default_low_balance_email_subject")]
    pub low_balance_email_subject: String,
    /// 余额不足提醒邮件 HTML 正文（支持 {{site_name}} {{balance}} {{threshold}}）
    #[serde(default = "default_low_balance_email_html")]
    pub low_balance_email_html: String,
    /// 余额不足提醒机器人消息模版（支持 {{site_name}} {{balance}} {{threshold}}）
    #[serde(default = "default_low_balance_bot_template")]
    pub low_balance_bot_template: String,
    /// 定时账单消耗汇总机器人消息模版（支持 {{site_name}} {{period_label}} {{period_range}} {{total_cost}} {{total_requests}} {{total_tokens}} {{balance}}）
    #[serde(default = "default_billing_digest_bot_template")]
    pub billing_digest_bot_template: String,
}

impl NotificationSettings {
    pub fn is_bot_platform_enabled(&self, platform: &str) -> bool {
        let p = platform.trim().to_ascii_lowercase();
        normalize_bot_platforms(&self.bot_platforms)
            .into_iter()
            .find(|item| item.platform == p)
            .map(|item| item.enabled)
            .unwrap_or(false)
    }
}

fn default_true_notif() -> bool {
    true
}

fn default_low_balance_threshold() -> f64 {
    100.0
}

pub fn default_low_balance_email_subject() -> String {
    "【{{site_name}}】账户余额不足提醒".to_string()
}

pub fn default_low_balance_email_html() -> String {
    r#"<div style="font-family: -apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, 'Helvetica Neue', Arial, sans-serif; max-width: 600px; margin: 0 auto; border: 1px solid #e8e8e8; border-radius: 8px;">
  <div style="padding: 30px;">
    <h2 style="color: #fa8c16; margin: 0 0 24px 0; font-size: 22px; font-weight: 600;">余额不足提醒</h2>
    <p style="color: #333; font-size: 16px; margin: 0 0 16px 0;">您好！</p>
    <p style="color: #333; font-size: 16px; margin: 0 0 24px 0;">您的账户可用余额已低于设定阈值，请及时充值以免影响服务使用。</p>
    <div style="background-color: #f5f5f5; padding: 20px; border-radius: 6px; margin-bottom: 24px;">
      <p style="color: #666; font-size: 14px; margin: 0 0 8px 0;">当前余额：<strong style="color: #fa541c; font-size: 18px;">{{balance}}</strong></p>
      <p style="color: #666; font-size: 14px; margin: 0;">提醒阈值：<strong>{{threshold}}</strong></p>
    </div>
    <div style="border-top: 1px dashed #e8e8e8; margin-top: 24px; padding-top: 16px;">
      <p style="color: #999; font-size: 12px; margin: 0;">此邮件由 {{site_name}} 系统根据您的通知订阅设置自动发送。</p>
    </div>
  </div>
</div>"#
    .to_string()
}

pub fn default_low_balance_bot_template() -> String {
    "【{{site_name}}】账户余额不足提醒\n您的账户可用余额已低于预警阈值，请及时充值以免影响服务调用。\n· 当前余额：{{balance}}\n· 提醒阈值：{{threshold}}".to_string()
}

pub fn default_billing_digest_bot_template() -> String {
    "【{{site_name}}】{{period_label}}账单消耗汇总\n统计周期：{{period_range}}\n· 消耗金额：{{total_cost}}\n· 调用次数：{{total_requests}} 次\n· 消耗 Tokens：{{total_tokens}}\n· 当前可用余额：{{balance}}".to_string()
}

/// 渲染余额提醒模版变量
pub fn render_low_balance_template(
    template: &str,
    site_name: &str,
    balance: &str,
    threshold: &str,
) -> String {
    template
        .replace("{{site_name}}", site_name)
        .replace("{{balance}}", balance)
        .replace("{{threshold}}", threshold)
}

/// 渲染定时账单消耗汇总模版变量
pub fn render_billing_digest_template(
    template: &str,
    site_name: &str,
    period_label: &str,
    period_range: &str,
    total_cost: &str,
    total_requests: &str,
    total_tokens: &str,
    balance: &str,
) -> String {
    template
        .replace("{{site_name}}", site_name)
        .replace("{{period_label}}", period_label)
        .replace("{{period_range}}", period_range)
        .replace("{{total_cost}}", total_cost)
        .replace("{{total_requests}}", total_requests)
        .replace("{{total_tokens}}", total_tokens)
        .replace("{{balance}}", balance)
}

impl Default for NotificationSettings {
    fn default() -> Self {
        Self {
            site_notification_enabled: false,
            sms_balance_notification: false,
            email_balance_notification: false,
            bot_balance_notification: false,
            bot_billing_digest_enabled: false,
            bot_platforms: default_bot_platforms(),
            web_notification_enabled: true,
            push_notification_enabled: true,
            do_not_disturb_enabled: true,
            low_balance_threshold: 100.0,
            low_balance_email_subject: default_low_balance_email_subject(),
            low_balance_email_html: default_low_balance_email_html(),
            low_balance_bot_template: default_low_balance_bot_template(),
            billing_digest_bot_template: default_billing_digest_bot_template(),
        }
    }
}

/// 销方开票主体配置（支持多主体及普票/专票资质配置）
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct SellerInvoiceSubject {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub company_name: String,
    #[serde(default)]
    pub tax_id: String,
    #[serde(default)]
    pub contact_email: Option<String>,
    #[serde(default)]
    pub company_address: Option<String>,
    #[serde(default)]
    pub company_phone: Option<String>,
    #[serde(default, alias = "website")]
    pub company_website: Option<String>,
    #[serde(default)]
    pub bank_name: Option<String>,
    #[serde(default)]
    pub bank_account: Option<String>,
    /// 是否支持增值税普通发票
    #[serde(default = "default_true")]
    pub support_normal: bool,
    /// 是否支持增值税专用发票
    #[serde(default)]
    pub support_special: bool,
    /// 是否为默认开票主体
    #[serde(default)]
    pub is_default: bool,
    /// 启用状态
    #[serde(default = "default_true")]
    pub enabled: bool,
}

/// 发票与收据全局设置
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct InvoiceSettings {
    #[serde(default = "default_true")]
    pub invoice_enabled: bool,
    #[serde(default = "default_invoice_mode")]
    pub invoice_mode: String,
    #[serde(default = "default_invoice_company_name")]
    pub invoice_company_name: String,
    #[serde(default = "default_invoice_tax_id")]
    pub invoice_tax_id: String,
    #[serde(default = "default_invoice_contact_email")]
    pub invoice_contact_email: String,
    #[serde(default = "default_invoice_company_address")]
    pub invoice_company_address: String,
    #[serde(default)]
    pub invoice_company_phone: String,
    #[serde(default, alias = "invoice_website")]
    pub invoice_company_website: String,
    #[serde(default = "default_invoice_currency_symbol")]
    pub invoice_currency_symbol: String,
    #[serde(default = "default_invoice_prefix")]
    pub invoice_prefix: String,
    #[serde(default = "default_receipt_prefix")]
    pub receipt_prefix: String,
    #[serde(default = "default_invoice_notes")]
    pub invoice_notes: String,
    #[serde(default = "default_true")]
    pub invoice_show_invoices: bool,
    #[serde(default = "default_true")]
    pub invoice_show_receipts: bool,
    #[serde(default = "default_china_min_amount")]
    pub china_min_amount: f64,
    #[serde(default = "default_china_invoice_content")]
    pub china_invoice_content: String,
    #[serde(default = "default_china_tax_rate")]
    pub china_tax_rate: f64,
    #[serde(default = "default_china_invoice_notice")]
    pub china_invoice_notice: String,
    /// 多开票主体与销方资质列表
    #[serde(default)]
    pub invoice_sellers: Vec<SellerInvoiceSubject>,
}

pub fn default_invoice_mode() -> String {
    "international".to_string()
}
pub fn default_invoice_company_name() -> String {
    String::new()
}
pub fn default_invoice_tax_id() -> String {
    String::new()
}
pub fn default_invoice_contact_email() -> String {
    String::new()
}
pub fn default_invoice_company_address() -> String {
    String::new()
}
pub fn default_invoice_currency_symbol() -> String {
    "$".to_string()
}
pub fn default_invoice_prefix() -> String {
    "INV-".to_string()
}
pub fn default_receipt_prefix() -> String {
    "REC-".to_string()
}
pub fn default_invoice_notes() -> String {
    "Thank you for your business! Payment has been processed in full.".to_string()
}
pub fn default_china_min_amount() -> f64 {
    100.0
}
pub fn default_china_invoice_content() -> String {
    "*信息技术服务*软件技术服务费".to_string()
}
pub fn default_china_tax_rate() -> f64 {
    6.0
}
pub fn default_china_invoice_notice() -> String {
    "增值税普通发票将在审核通过后发送至填写的邮箱。".to_string()
}

impl InvoiceSettings {
    /// 历史代码曾把旧金山样例销方写入默认配置；商用环境不得印到正式发票上。
    pub fn clear_placeholder_issuer(&mut self) {
        const DEMO_NAME: &str = "TokensByte Inc.";
        const DEMO_TAX: &str = "US-987654321";
        const DEMO_EMAIL: &str = "billing@tokensbyte.com";
        const DEMO_ADDR: &str = "100 Innovation Way, Suite 300, San Francisco, CA 94107";
        let is_demo = self.invoice_tax_id == DEMO_TAX
            || self.invoice_company_address == DEMO_ADDR
            || self.invoice_contact_email == DEMO_EMAIL;
        if is_demo {
            if self.invoice_company_name == DEMO_NAME {
                self.invoice_company_name.clear();
            }
            if self.invoice_tax_id == DEMO_TAX {
                self.invoice_tax_id.clear();
            }
            if self.invoice_company_address == DEMO_ADDR {
                self.invoice_company_address.clear();
            }
            if self.invoice_contact_email == DEMO_EMAIL {
                self.invoice_contact_email.clear();
            }
        }
        self.invoice_sellers.retain(|seller| {
            seller.tax_id != DEMO_TAX
                && seller.company_address.as_deref() != Some(DEMO_ADDR)
                && seller.contact_email.as_deref() != Some(DEMO_EMAIL)
        });
    }

    /// 获取当前有效的开票主体列表，如果未配置 invoice_sellers 则根据旧配置自动生成默认主体
    pub fn get_effective_sellers(&self) -> Vec<SellerInvoiceSubject> {
        if !self.invoice_sellers.is_empty() {
            return self.invoice_sellers.clone();
        }
        if !self.invoice_company_name.is_empty() {
            vec![SellerInvoiceSubject {
                id: "default_seller".to_string(),
                company_name: self.invoice_company_name.clone(),
                tax_id: self.invoice_tax_id.clone(),
                contact_email: if self.invoice_contact_email.is_empty() {
                    None
                } else {
                    Some(self.invoice_contact_email.clone())
                },
                company_address: if self.invoice_company_address.is_empty() {
                    None
                } else {
                    Some(self.invoice_company_address.clone())
                },
                company_phone: if self.invoice_company_phone.is_empty() {
                    None
                } else {
                    Some(self.invoice_company_phone.clone())
                },
                company_website: if self.invoice_company_website.is_empty() {
                    None
                } else {
                    Some(self.invoice_company_website.clone())
                },
                bank_name: None,
                bank_account: None,
                support_normal: true,
                support_special: true,
                is_default: true,
                enabled: true,
            }]
        } else {
            Vec::new()
        }
    }
}

impl Default for InvoiceSettings {
    fn default() -> Self {
        Self {
            invoice_enabled: true,
            invoice_mode: default_invoice_mode(),
            invoice_company_name: default_invoice_company_name(),
            invoice_tax_id: default_invoice_tax_id(),
            invoice_contact_email: default_invoice_contact_email(),
            invoice_company_address: default_invoice_company_address(),
            invoice_company_phone: String::new(),
            invoice_company_website: String::new(),
            invoice_currency_symbol: default_invoice_currency_symbol(),
            invoice_prefix: default_invoice_prefix(),
            receipt_prefix: default_receipt_prefix(),
            invoice_notes: default_invoice_notes(),
            invoice_show_invoices: true,
            invoice_show_receipts: true,
            china_min_amount: default_china_min_amount(),
            china_invoice_content: default_china_invoice_content(),
            china_tax_rate: default_china_tax_rate(),
            china_invoice_notice: default_china_invoice_notice(),
            invoice_sellers: Vec::new(),
        }
    }
}

/// 充值赠金活动单档位配置
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
pub struct RechargePromoTier {
    /// 指定充值额度（站点默认货币，如 100.0）
    pub recharge_amount: f64,
    /// 赠送金数量（站点默认货币，如 10.0）
    pub gift_amount: f64,
}

pub fn default_promo_match_mode() -> String {
    "tier".to_string()
}

pub fn default_promo_limit_type() -> String {
    "per_user_total".to_string()
}

pub fn default_promo_max_times() -> i64 {
    1
}

/// 单个充值赠金营销活动
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
pub struct RechargePromoCampaign {
    pub id: String,
    pub name: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// 活动开始时间（RFC3339 / ISO 8601 或 YYYY-MM-DD HH:MM:SS）
    pub start_time: String,
    /// 活动结束时间（RFC3339 / ISO 8601 或 YYYY-MM-DD HH:MM:SS，长期活动可为空）
    #[serde(default)]
    pub end_time: String,
    /// 是否长期有效（无截止时间，仅需起始时间）
    #[serde(default)]
    pub is_permanent: bool,
    /// 适用支付渠道（如 alipay, wechat, lakala_alipay, lakala_wechat, allinpay_alipay, allinpay_wechat, stripe, hyperbc, anyway）
    #[serde(default)]
    pub channels: Vec<String>,
    /// 额度匹配模式: "exact" = 指定额度精确匹配, "tier" = 满额阶梯匹配, "loop" = 每满循环加赠
    #[serde(default = "default_promo_match_mode")]
    pub match_mode: String,
    /// 单笔最高赠送金封顶（0 或 None 表示不封顶，主要用于 loop 每满循环加赠模式）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_gift_cap: Option<f64>,
    /// 参与次数限制: "unlimited" = 不限次, "per_user_total" = 活动期每人累计限N次, "per_user_daily" = 活动期每人每日限N次
    #[serde(default = "default_promo_limit_type")]
    pub limit_type: String,
    #[serde(default = "default_promo_max_times")]
    pub max_times_per_user: i64,
    /// 充值额度与赠送金额档位
    #[serde(default)]
    pub tiers: Vec<RechargePromoTier>,
    /// 管理后台展示用的已发放笔数（只读聚合字段，不落库）
    #[serde(default, skip_deserializing)]
    pub granted_count: i64,
    /// 管理后台展示用的累计已赠金额（只读聚合字段，不落库）
    #[serde(default, skip_deserializing)]
    pub granted_amount: f64,
}

/// 充值赠金营销活动设置集合
#[derive(Debug, Serialize, Deserialize, Clone, Default)]
pub struct RechargePromotionSettings {
    #[serde(default)]
    pub campaigns: Vec<RechargePromoCampaign>,
}

/// 解析充值营销活动时间字符串为 UTC 时间
pub fn parse_promo_timestamp(raw: &str) -> Option<chrono::DateTime<chrono::Utc>> {
    use chrono::{DateTime, FixedOffset, NaiveDateTime, TimeZone, Utc};
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }
    if let Ok(dt) = DateTime::parse_from_rfc3339(s) {
        return Some(dt.with_timezone(&Utc));
    }
    let cn_tz = FixedOffset::east_opt(8 * 3600)?;
    for fmt in [
        "%Y-%m-%d %H:%M:%S",
        "%Y-%m-%dT%H:%M:%S",
        "%Y-%m-%d %H:%M",
        "%Y/%m/%d %H:%M:%S",
    ] {
        if let Ok(naive) = NaiveDateTime::parse_from_str(s, fmt) {
            if let Some(local_dt) = cn_tz.from_local_datetime(&naive).single() {
                return Some(local_dt.with_timezone(&Utc));
            }
        }
    }
    if let Ok(ts) = s.parse::<i64>() {
        if ts > 1_000_000_000_000 {
            return DateTime::from_timestamp_millis(ts);
        }
        return DateTime::from_timestamp(ts, 0);
    }
    None
}

impl RechargePromoCampaign {
    /// 是否为长期有效活动（无截止时间或设为 2099 远期）
    pub fn is_permanent_promo(&self) -> bool {
        self.is_permanent || self.end_time.trim().is_empty() || self.end_time.starts_with("2099")
    }

    /// 判断活动在指定 UTC 时间点是否处于开启且有效期内
    pub fn is_active_at(&self, at_utc: chrono::DateTime<chrono::Utc>) -> bool {
        if !self.enabled {
            return false;
        }
        let Some(start) = parse_promo_timestamp(&self.start_time) else {
            return false;
        };
        if self.is_permanent_promo() {
            return start <= at_utc;
        }
        let Some(end) = parse_promo_timestamp(&self.end_time) else {
            return false;
        };
        start <= at_utc && at_utc <= end
    }

    /// 判断支付渠道是否命中本活动配置的渠道列表
    pub fn channel_matches(&self, payment_method: &str) -> bool {
        let pm = payment_method.trim();
        if pm.is_empty() {
            return false;
        }
        self.channels.iter().any(|ch| {
            let c = ch.trim();
            c == pm
                || (c == "lakala" && pm.starts_with("lakala_"))
                || (pm == "lakala" && c.starts_with("lakala_"))
                || (c == "allinpay" && pm.starts_with("allinpay_"))
                || (pm == "allinpay" && c.starts_with("allinpay_"))
        })
    }

    /// 根据实际充值本金匹配本活动可获得的赠送金（默认货币，规整到分）
    pub fn match_tier_gift(&self, recharge_amount: f64) -> Option<f64> {
        if !recharge_amount.is_finite() || recharge_amount <= 0.0 || self.tiers.is_empty() {
            return None;
        }
        let mode = self.match_mode.trim();

        // 1. 每满循环加赠模式（按基准档位倍数向下取整，如每满 100 送 2，充 310 送 6，零头不跨档）
        if mode == "loop" {
            let Some(base_tier) = self.tiers.iter().find(|t| {
                t.recharge_amount.is_finite()
                    && t.recharge_amount > 0.0
                    && t.gift_amount.is_finite()
                    && t.gift_amount > 0.0
            }) else {
                return None;
            };
            let base_recharge = base_tier.recharge_amount;
            let base_gift = base_tier.gift_amount;
            let count = ((recharge_amount + 1e-6) / base_recharge).floor() as i64;
            if count < 1 {
                return None;
            }
            let mut total_gift = (count as f64) * base_gift;
            if let Some(cap) = self.max_gift_cap {
                if cap.is_finite() && cap > 0.0 && total_gift > cap {
                    total_gift = cap;
                }
            }
            return Some(crate::money::round_money(total_gift));
        }

        // 2. 满额阶梯 (tier) 或精确匹配 (exact)
        let is_tier_mode = mode == "tier";
        let mut best_tier: Option<&RechargePromoTier> = None;

        for tier in &self.tiers {
            if !tier.recharge_amount.is_finite()
                || tier.recharge_amount <= 0.0
                || !tier.gift_amount.is_finite()
                || tier.gift_amount <= 0.0
            {
                continue;
            }
            let matched = if is_tier_mode {
                recharge_amount + 1e-6 >= tier.recharge_amount
            } else {
                (recharge_amount - tier.recharge_amount).abs() < 0.005
            };
            if matched {
                match best_tier {
                    None => best_tier = Some(tier),
                    Some(prev) => {
                        if tier.gift_amount > prev.gift_amount + 1e-6
                            || ((tier.gift_amount - prev.gift_amount).abs() <= 1e-6
                                && tier.recharge_amount > prev.recharge_amount)
                        {
                            best_tier = Some(tier);
                        }
                    }
                }
            }
        }

        best_tier.map(|t| crate::money::round_money(t.gift_amount))
    }
}

pub fn validate_recharge_promotions(settings: &RechargePromotionSettings) -> Result<(), String> {
    for (idx, c) in settings.campaigns.iter().enumerate() {
        let label = if c.name.trim().is_empty() {
            format!("第 {} 个营销活动", idx + 1)
        } else {
            format!("营销活动「{}」", c.name.trim())
        };
        if c.id.trim().is_empty() {
            return Err(format!("{label} 缺少活动 ID"));
        }
        if c.name.trim().is_empty() {
            return Err(format!("{label} 名称不能为空"));
        }
        let is_permanent = c.is_permanent_promo();
        let Some(start) = parse_promo_timestamp(&c.start_time) else {
            return Err(format!("{label} 开始时间格式无效"));
        };
        if !is_permanent {
            let Some(end) = parse_promo_timestamp(&c.end_time) else {
                return Err(format!("{label} 结束时间格式无效"));
            };
            if start >= end {
                return Err(format!("{label} 结束时间必须晚于开始时间"));
            }
        }
        if c.channels.iter().all(|ch| ch.trim().is_empty()) {
            return Err(format!("{label} 请至少选择一个适用支付渠道"));
        }
        let mode = c.match_mode.trim();
        if mode != "exact" && mode != "tier" && mode != "loop" {
            return Err(format!("{label} 额度匹配模式无效"));
        }
        if let Some(cap) = c.max_gift_cap {
            if !cap.is_finite() || cap < 0.0 {
                return Err(format!("{label} 单笔最高赠送封顶金额不能为负数"));
            }
        }
        let limit_type = c.limit_type.trim();
        if limit_type != "unlimited"
            && limit_type != "per_user_total"
            && limit_type != "per_user_daily"
        {
            return Err(format!("{label} 参与次数限制类型无效"));
        }
        if limit_type != "unlimited" && c.max_times_per_user < 1 {
            return Err(format!("{label} 每人可参与次数必须大于或等于 1"));
        }
        if c.tiers.is_empty() {
            return Err(format!("{label} 请至少配置一个充值赠金档位"));
        }
        for (t_idx, tier) in c.tiers.iter().enumerate() {
            if !tier.recharge_amount.is_finite() || tier.recharge_amount < 0.01 {
                return Err(format!(
                    "{label} 第 {} 个档位的充值额度必须大于或等于 0.01",
                    t_idx + 1
                ));
            }
            if !tier.gift_amount.is_finite() || tier.gift_amount < 0.01 {
                return Err(format!(
                    "{label} 第 {} 个档位的赠送金数量必须大于或等于 0.01",
                    t_idx + 1
                ));
            }
            for prev in &c.tiers[..t_idx] {
                if (prev.recharge_amount - tier.recharge_amount).abs() < 0.005 {
                    return Err(format!(
                        "{label} 存在重复的充值额度档位：{:.2}",
                        tier.recharge_amount
                    ));
                }
            }
        }
    }
    Ok(())
}

/// 聚合所有设置（读取）
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct AllSettings {
    #[serde(default)]
    pub site: SiteSettings,
    #[serde(default)]
    pub currency: CurrencySettings,
    #[serde(default)]
    pub login: LoginSettings,
    #[serde(default)]
    pub registration: RegistrationSettings,
    #[serde(default)]
    pub smtp: SMTPSettings,
    #[serde(default)]
    pub sms: Option<SmsSettings>,
    #[serde(default)]
    pub marketing: MarketingSettings,
    #[serde(default)]
    pub database: DatabaseSettings,
    #[serde(default)]
    pub payment_wechat: Option<PaymentWechatSettings>,
    #[serde(default)]
    pub payment_alipay: Option<PaymentAlipaySettings>,
    #[serde(default)]
    pub payment_stripe: Option<PaymentStripeSettings>,
    #[serde(default)]
    pub payment_hyperbc: Option<PaymentHyperbcSettings>,
    #[serde(default)]
    pub payment_allinpay: Option<PaymentAllinpaySettings>,
    #[serde(default)]
    pub payment_lakala: Option<PaymentLakalaSettings>,
    #[serde(default)]
    pub payment_anyway: Option<PaymentAnywaySettings>,
    #[serde(default)]
    pub payment_infini: Option<PaymentInfiniSettings>,
    #[serde(default)]
    pub payment_antom: Option<PaymentAntomSettings>,
    /// 支付渠道展示/排序/分渠道开关（与密钥配置解耦）
    #[serde(default)]
    pub payment_channels_ui: Option<PaymentChannelsUiSettings>,
    /// 支付渠道运行期故障状态与最多 10 条故障日志（仅管理端可见）
    #[serde(default)]
    pub payment_channel_faults: Option<PaymentChannelFaultsSettings>,
    #[serde(default)]
    pub google_oauth: Option<GoogleOAuthSettings>,
    #[serde(default)]
    pub wechat_oauth: Option<WechatOAuthSettings>,
    #[serde(default)]
    pub agreement: AgreementSettings,
    #[serde(default)]
    pub storage: Option<StorageSettings>,
    #[serde(default)]
    pub log_cleanup: Option<LogCleanupSettings>,
    #[serde(default)]
    pub menu_config: Option<MenuConfigSettings>,
    #[serde(default)]
    pub notification: NotificationSettings,
    #[serde(default)]
    pub relay: RelaySettings,
    #[serde(default)]
    pub invoices: Option<InvoiceSettings>,
    #[serde(default)]
    pub recharge_promotions: Option<RechargePromotionSettings>,
    #[serde(default, skip_deserializing)]
    pub server_timezone: Option<String>,
    #[serde(default, skip_deserializing)]
    pub server_time: Option<String>,
    #[serde(default, skip_deserializing)]
    pub system_version: Option<String>,
    #[serde(default, skip_deserializing)]
    pub is_open_source: bool,
    /// 当前活跃管理端 API 前缀（仅管理端配置读取/更新响应填充，便于修改 admin_path 轮换后前端即时切换）
    #[serde(default, skip_serializing_if = "Option::is_none", skip_deserializing)]
    pub admin_api_prefix: Option<String>,
}

/// 更新设置请求（写入）
#[derive(Debug, Serialize, Deserialize)]
pub struct UpdateSettingsRequest {
    #[serde(default)]
    pub site: Option<serde_json::Value>,
    #[serde(default)]
    pub currency: Option<serde_json::Value>,
    #[serde(default)]
    pub login: Option<serde_json::Value>,
    #[serde(default)]
    pub registration: Option<serde_json::Value>,
    #[serde(default)]
    pub smtp: Option<serde_json::Value>,
    #[serde(default)]
    pub sms: Option<serde_json::Value>,
    #[serde(default)]
    pub marketing: Option<serde_json::Value>,
    #[serde(default)]
    pub database: Option<serde_json::Value>,
    #[serde(default)]
    pub payment_wechat: Option<serde_json::Value>,
    #[serde(default)]
    pub payment_alipay: Option<serde_json::Value>,
    #[serde(default)]
    pub payment_stripe: Option<serde_json::Value>,
    #[serde(default)]
    pub payment_hyperbc: Option<serde_json::Value>,
    #[serde(default)]
    pub payment_allinpay: Option<serde_json::Value>,
    #[serde(default)]
    pub payment_lakala: Option<serde_json::Value>,
    #[serde(default)]
    pub payment_anyway: Option<serde_json::Value>,
    #[serde(default)]
    pub payment_infini: Option<serde_json::Value>,
    #[serde(default)]
    pub payment_antom: Option<serde_json::Value>,
    #[serde(default)]
    pub payment_channels_ui: Option<serde_json::Value>,
    #[serde(default)]
    pub google_oauth: Option<serde_json::Value>,
    #[serde(default)]
    pub wechat_oauth: Option<serde_json::Value>,
    #[serde(default)]
    pub agreement: Option<serde_json::Value>,
    #[serde(default)]
    pub storage: Option<serde_json::Value>,
    #[serde(default)]
    pub log_cleanup: Option<serde_json::Value>,
    #[serde(default)]
    pub menu_config: Option<serde_json::Value>,
    #[serde(default)]
    pub notification: Option<serde_json::Value>,
    #[serde(default)]
    pub relay: Option<serde_json::Value>,
    #[serde(default)]
    pub invoices: Option<serde_json::Value>,
    #[serde(default)]
    pub recharge_promotions: Option<serde_json::Value>,
}

// ════════════════════════════════════════════════════════════════════════════
// 【安全原则】公开接口返回的数据结构（白名单隔离）
//
// 以下 PublicSettings 系列结构体用于无需认证的公开接口返回值。
// 系统安全原则：密钥、密码、Secret、Webhook、数据库信息、内网 IP 名单、销方财务信息
// （税号/开户行/对公银行账号/地址/电话/邮箱）等内部机密绝不暴露到公开接口。
// 严禁直接把 InvoiceSettings、Payment*Settings 等管理端完整结构体挂入 PublicSettings；
// 新增设置默认仅添加到 AllSettings，确需公开时必须使用专用 Public* 白名单结构体直接反序列化
// 并补充防漏单测。此原则必须被所有开发者（包括 AI）严格遵守。
// ════════════════════════════════════════════════════════════════════════════

/// 公开注册设置 — 仅暴露注册方式开关与绑定策略，隐藏 IP 限制、邮箱白名单等防刷细节
#[derive(Debug, Serialize, Clone, Default)]
pub struct PublicRegistrationSettings {
    #[serde(default)]
    pub enable_username_registration: bool,
    #[serde(default)]
    pub enable_email_registration: bool,
    #[serde(default)]
    pub enable_mobile_registration: bool,
    #[serde(default)]
    pub enable_wechat_registration: bool,
    #[serde(default)]
    pub enable_google_registration: bool,
    #[serde(default)]
    pub enable_password_recovery: bool,
    #[serde(default)]
    pub require_bind_mobile: bool,
    #[serde(default)]
    pub require_bind_email: bool,
    #[serde(default = "default_bind_enforcement")]
    pub bind_enforcement: String,
    #[serde(default)]
    pub enable_user_kyc: bool,
    #[serde(default)]
    pub allow_international_mobile: bool,
}

impl From<&RegistrationSettings> for PublicRegistrationSettings {
    fn from(r: &RegistrationSettings) -> Self {
        Self {
            enable_username_registration: r.enable_username_registration,
            enable_email_registration: r.enable_email_registration,
            enable_mobile_registration: r.enable_mobile_registration,
            enable_wechat_registration: r.enable_wechat_registration,
            enable_google_registration: r.enable_google_registration,
            enable_password_recovery: r.enable_password_recovery,
            require_bind_mobile: r.require_bind_mobile,
            require_bind_email: r.require_bind_email,
            bind_enforcement: if r.bind_enforcement.is_empty() {
                default_bind_enforcement()
            } else {
                r.bind_enforcement.clone()
            },
            enable_user_kyc: r.enable_user_kyc,
            allow_international_mobile: r.allow_international_mobile,
        }
    }
}

/// 公开充值直升阶梯规则（不含任何内部权限/白名单配置）
#[derive(Debug, Serialize, Clone)]
pub struct PublicRechargeUpgradeRule {
    pub rule_type: String,
    pub min_amount: f64,
    pub target_group_key: String,
    pub target_level_name: String,
    pub target_discount: f64,
}

/// 公开营销设置 — 暴露开关与充值直升阶梯展示规则，隐藏注册赠送具体金额与原等级白名单
#[derive(Debug, Serialize, Clone, Default)]
pub struct PublicMarketingSettings {
    #[serde(default)]
    pub enable_registration_gift: bool,
    #[serde(default)]
    pub enable_redemption: bool,
    #[serde(default)]
    pub enable_recharge_level_upgrade: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub recharge_upgrade_rules: Vec<PublicRechargeUpgradeRule>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_cumulative_recharge: Option<f64>,
}

impl From<&MarketingSettings> for PublicMarketingSettings {
    fn from(m: &MarketingSettings) -> Self {
        Self {
            enable_registration_gift: m.enable_registration_gift,
            enable_redemption: m.enable_redemption,
            enable_recharge_level_upgrade: m.enable_recharge_level_upgrade,
            recharge_upgrade_rules: Vec::new(),
            user_cumulative_recharge: None,
        }
    }
}

/// 公开支付状态 — 仅暴露各支付渠道的启用开关，不含任何密钥/密码/私钥
#[derive(Debug, Serialize, Clone, Default)]
pub struct PublicPaymentStatus {
    #[serde(default)]
    pub wechat_enabled: bool,
    #[serde(default)]
    pub alipay_enabled: bool,
    #[serde(default)]
    pub stripe_enabled: bool,
    #[serde(default)]
    pub hyperbc_enabled: bool,
    #[serde(default)]
    pub allinpay_enabled: bool,
    #[serde(default)]
    pub lakala_enabled: bool,
}

/// 公开通知设置
#[derive(Debug, Serialize, Clone, Default)]
pub struct PublicNotificationSettings {
    #[serde(default)]
    pub site_notification_enabled: bool,
    #[serde(default)]
    pub sms_balance_notification: bool,
    #[serde(default)]
    pub email_balance_notification: bool,
    #[serde(default)]
    pub bot_balance_notification: bool,
    #[serde(default)]
    pub bot_billing_digest_enabled: bool,
    #[serde(default)]
    pub bot_platforms: Vec<BotPlatformItem>,
    #[serde(default)]
    pub web_notification_enabled: bool,
    #[serde(default)]
    pub push_notification_enabled: bool,
    #[serde(default)]
    pub do_not_disturb_enabled: bool,
    #[serde(default)]
    pub low_balance_threshold: f64,
}

impl From<&NotificationSettings> for PublicNotificationSettings {
    fn from(n: &NotificationSettings) -> Self {
        Self {
            site_notification_enabled: n.site_notification_enabled,
            sms_balance_notification: n.sms_balance_notification,
            email_balance_notification: n.email_balance_notification,
            bot_balance_notification: n.bot_balance_notification,
            bot_billing_digest_enabled: n.bot_billing_digest_enabled,
            bot_platforms: normalize_bot_platforms(&n.bot_platforms),
            web_notification_enabled: n.web_notification_enabled,
            push_notification_enabled: n.push_notification_enabled,
            do_not_disturb_enabled: n.do_not_disturb_enabled,
            low_balance_threshold: if n.low_balance_threshold > 0.0 {
                n.low_balance_threshold
            } else {
                100.0
            },
        }
    }
}

/// 公开开票配置 — 仅反序列化并暴露前端菜单与展示所需的开关与样式字段，
/// 物理隔离销方开票主体（税号、开户行、对公银行账号、地址、电话、邮箱等财务敏感信息）
#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct PublicInvoiceSettings {
    pub invoice_enabled: bool,
    pub invoice_mode: String,
    pub invoice_currency_symbol: String,
    pub invoice_show_invoices: bool,
    pub invoice_show_receipts: bool,
}

impl Default for PublicInvoiceSettings {
    fn default() -> Self {
        Self {
            invoice_enabled: true,
            invoice_mode: default_invoice_mode(),
            invoice_currency_symbol: default_invoice_currency_symbol(),
            invoice_show_invoices: true,
            invoice_show_receipts: true,
        }
    }
}

/// 公开设置聚合 — 仅包含前端 UI 渲染所需的安全数据
///
/// 【安全】不包含任何密钥、密码、Secret、数据库、支付、SMTP、短信、存储及销方银行账户等隐私配置。
/// OAuth 仅暴露 client_id / app_id（前端发起 OAuth 跳转必需），不暴露 secret。
#[derive(Debug, Serialize, Clone)]
pub struct PublicSettings {
    #[serde(default)]
    pub is_open_source: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub merchant: Option<PublicMerchant>,
    #[serde(default)]
    pub merchant_domain: bool,
    #[serde(default)]
    pub system_version: String,
    #[serde(default)]
    pub site: SiteSettings,
    #[serde(default)]
    pub currency: CurrencySettings,
    #[serde(default)]
    pub login: LoginSettings,
    #[serde(default)]
    pub registration: PublicRegistrationSettings,
    #[serde(default)]
    pub marketing: PublicMarketingSettings,
    /// 各支付渠道启用状态（仅布尔值，不含密钥；仅已验活登录态返回）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payment: Option<PublicPaymentStatus>,
    /// 支付渠道列表（排序/展示名/副标题/logo/启用，不含密钥；仅已验活登录态返回）
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub payment_channels: Vec<PublicPaymentChannel>,
    /// 充值弹窗卡片顺序，含平铺子卡片。空表示按渠道排序（仅已验活登录态返回）
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub payment_display_order: Vec<String>,
    #[serde(default)]
    pub agreement: AgreementSettings,
    /// 微信 OAuth app_id（前端扫码绑定/登录需要），不含 app_secret
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub wechat_oauth_app_id: Option<String>,
    /// 微信 OAuth 授权回调主域名源（带 scheme，如 https://old.com），用于多域名免审中继
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub wechat_oauth_callback_domain: Option<String>,
    /// Google OAuth client_id（前端 OAuth 跳转需要），不含 client_secret
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub google_oauth_client_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub menu_config: Option<MenuConfigSettings>,
    #[serde(default)]
    pub notification: PublicNotificationSettings,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default)]
    pub invoices: Option<PublicInvoiceSettings>,
    /// 当前启用且在有效期内的充值赠金活动（仅已验活登录态返回，按用户频次过滤）
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub recharge_promotions: Vec<RechargePromoCampaign>,
    /// 当前部署实例的管理端 API 前缀（仅已验活管理员或精确命中 `admin_path` 且未触发限流时返回）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub admin_api_prefix: Option<String>,
    /// 仅当请求携带了 Bearer Token 且服务端验活未通过（过期、改密、禁用或后台安全地址已变更）时为 true；匿名与有效会话恒省略
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub auth_invalid: bool,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct PublicMerchant {
    #[serde(default)]
    pub playground_enabled: bool,
    #[serde(default)]
    pub playground_2026_enabled: bool,
    pub code: String,
    pub name: String,
    pub contact: String,
}

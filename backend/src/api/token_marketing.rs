/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use axum::{
    extract::{Multipart, Path, State},
    Json,
};
use chrono::Utc;
use serde_json::json;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};

use crate::{
    error::{AppError, AppResult},
    models::{
        CreateTokenMarketingReq, TokenMarketingItem, UpdateTokenMarketingReq,
        UpdateTokenMarketingSettingsReq,
    },
    services::object_store::SiteFolder,
    time_system::DbTs,
    AppState,
};

static PRESET_CHECKED: AtomicBool = AtomicBool::new(false);
const TOKEN_MARKETING_ENABLED_KEY: &str = "token_marketing_enabled";

async fn is_token_marketing_enabled(state: &Arc<AppState>) -> bool {
    crate::api::settings::get_setting(state, TOKEN_MARKETING_ENABLED_KEY, false)
        .await
        .unwrap_or(false)
}

struct TokenMarketingPreset {
    title: &'static str,
    logo: &'static str,
    call_url: &'static str,
    image_text_tutorial: &'static str,
    mcp_call_url: &'static str,
    mcp_image_text_tutorial: &'static str,
    sort_order: i64,
}

const DEFAULT_PRESETS: &[TokenMarketingPreset] = &[
    TokenMarketingPreset {
        title: "WorkBuddy",
        logo: "/assets/icons/lobe/workbuddy.svg",
        call_url: "{{base_url}}/v1/chat/completions",
        image_text_tutorial: r#"<h3>一、前置准备</h3><p>在配置 WorkBuddy 自定义模型前，请先在本站控制台获取以下三项对接凭证：</p><ol><li><strong>API 接口地址</strong>：使用上方 API 调用网址 <code>{{base_url}}/v1/chat/completions</code>（注意必须在站点域名后补全 <code>/v1/chat/completions</code>）。</li><li><strong>API 令牌（API Key）</strong>：在当前「令牌管理」页面点击 <strong>「创建 API 令牌」</strong>，复制生成的以 <code>sk-</code> 开头的密钥。</li><li><strong>模型名称（Model ID）</strong>：前往顶部导航栏 <strong>「模型广场」</strong> 找到所需模型，点击复制完整模型 ID（例如 <code>doubao-seed-2-1-lite-260915</code>）。</li></ol><hr/><h3>二、图文接入步骤</h3><h4>步骤 1：打开设置，进入模型管理</h4><p>1. 打开 WorkBuddy 客户端，在左侧导航栏的 <strong>「功能」</strong> 分类下点击 <strong>「模型」</strong>。<br/>2. 在右侧 <strong>「自定义模型」</strong> 区域，点击右上角的 <strong>「添加模型」</strong> 按钮（配置会自动保存至本地 <code>~/.workbuddy/models.json</code> 或 <code>%USERPROFILE%\.workbuddy\models.json</code>）。</p><p><img src="/assets/docs/workbuddy/image1.png" alt="进入模型设置并添加模型" style="max-width: 100%; border-radius: 8px; margin: 8px 0;" /></p><h4>步骤 2：选择供应商为「自定义」</h4><p>1. 在弹出的 <strong>「添加模型」</strong> 窗口中，点击 <strong>「供应商（仅支持 OpenAI 兼容协议 API）」</strong> 下拉框。<br/>2. 将下拉列表滚动到底部 <strong>「其他」</strong> 分类，点击选择 <strong>「自定义」</strong>。</p><p><img src="/assets/docs/workbuddy/image2.png" alt="选择供应商为自定义" style="max-width: 100%; border-radius: 8px; margin: 8px 0;" /></p><h4>步骤 3：配置接口地址、密钥与模型参数</h4><p>参考下图指引，将控制台获取的信息依次填入对应输入框：</p><p><img src="/assets/docs/workbuddy/image3.png" alt="配置接口与模型参数" style="max-width: 100%; border-radius: 8px; margin: 8px 0;" /></p><ol><li><strong>接口地址</strong>：填入完整对话端点地址 <code>{{base_url}}/v1/chat/completions</code>（<strong>重要：末尾必须补全 <code>/v1/chat/completions</code></strong>）。</li><li><strong>API Key</strong>：粘贴在「令牌管理」中复制的 <code>sk-</code> 密钥。</li><li><strong>连通性校验</strong>：填写地址与密钥后，点击右侧 <strong>「测试连接」</strong>，弹出 <strong>「连接成功」</strong> 提示后再继续。</li><li><strong>模型名称</strong>：粘贴从「模型广场」复制的标准模型名称（如 <code>doubao-seed-2-1-lite-260915</code>）。</li><li><strong>高级配置</strong>（按需勾选）：支持 Function Calling 勾选「工具调用」；多模态视觉模型勾选「图片输入」；DeepSeek-R1 / Thinking 等推理模型勾选「思考模式 / 允许关闭思考」。</li><li>点击右下角 <strong>「保存」</strong> 完成添加。</li></ol><h4>步骤 4：在会话中选择模型并开始使用</h4><p>1. 回到 WorkBuddy 对话界面，在底部输入框右下角的模型切换下拉框中，选择刚刚添加的自定义模型。<br/>2. 发送任意消息（如“你好”），即可通过本站高速网关调用大模型。</p><p><img src="/assets/docs/workbuddy/image4.png" alt="在对话中选择模型并验证使用" style="max-width: 100%; border-radius: 8px; margin: 8px 0;" /></p><hr/><h3>三、常见问题排查 (FAQ)</h3><ul><li><strong>点击「测试连接」报错或无响应？</strong> 请确认接口地址末尾已补全 <code>/v1/chat/completions</code>，且无多余空格。</li><li><strong>提示 401 Unauthorized？</strong> 请确认复制的 <code>sk-</code> 令牌处于启用状态、未过期且账户余额充足。</li><li><strong>返回 404 Not Found 或 Model Not Found？</strong> 请核对填写的「模型名称」是否与本站「模型广场」中的模型 ID 严格一致（区分大小写与连字符）。</li></ul>"#,
        mcp_call_url: "{{base_url}}/mcp",
        mcp_image_text_tutorial: r#"<h3>一、前置准备</h3><p>WorkBuddy 支持通过 <strong>自定义连接器（HTTP + Bearer 密钥）</strong> 接入本站 MCP 服务，在对话任务中直接调用本站聊天、生图、改图、视频、音频、向量及余额查询工具。</p><ol><li><strong>MCP 服务地址</strong>：<code>{{base_url}}/mcp</code></li><li><strong>API 令牌</strong>：在当前「令牌管理」页面创建并复制 <code>sk-</code> 密钥（或前往 <code>{{base_url}}/mcp#workbuddy</code> 选择已有令牌后一键复制完整 JSON）。</li></ol><hr/><h3>二、配置接入步骤</h3><ol><li><strong>进入连接器中心</strong>：打开 WorkBuddy 客户端，在左侧导航点击 <strong>「专家 · 技能 · 连接器」</strong>，进入顶部 <strong>「连接器」</strong> 标签页。</li><li><strong>打开 MCP 服务管理</strong>：点击右上角 <strong>「自定义连接器」</strong>，在弹出的「MCP 服务管理」窗口中点击 <strong>「+ 添加 MCP」</strong>（对应本地 <code>~/.workbuddy-ai/mcp.json</code>）。</li><li><strong>追加配置并保存</strong>：将下方配置加入 <code>mcpServers</code> 中并保存（若已有其他连接器请合并节点，勿覆盖原有条目）：<pre>{
  "mcpServers": {
    "site-mcp": {
      "type": "http",
      "url": "{{base_url}}/mcp",
      "headers": {
        "Authorization": "Bearer sk-你的API令牌"
      }
    }
  }
}</pre></li><li><strong>信任并开启</strong>：点击左上角「返回列表」，找到 <code>site-mcp</code> 卡片确认开启或信任，随后在「新建任务」中即可直接用自然语言吩咐生成图片、视频或查询钱包余额。</li></ol><hr/><h3>三、常见问题排查 (FAQ)</h3><ul><li><strong>非本机访问提示连接失败？</strong> WorkBuddy 装在本机可使用当前地址；若运行在其它机器上，请确保地址为可公网访问的 HTTPS 域名。</li><li><strong>调用报 401 Unauthorized？</strong> 请确认 <code>Authorization</code> 请求头包含 <code>Bearer </code> 前缀，密钥未停用且站点已启用「MCP 服务」插件。</li></ul>"#,
        sort_order: 100,
    },
    TokenMarketingPreset {
        title: "豆包工作",
        logo: "/assets/icons/lobe/doubao.svg",
        call_url: "",
        image_text_tutorial: "",
        mcp_call_url: "{{base_url}}/mcp",
        mcp_image_text_tutorial: r#"<h3>一、前置准备</h3><p>豆包工作原生支持通过 <strong>Streamable HTTP + OAuth 2.0</strong> 一键连接本站 MCP 服务，<strong>无需手动填写 API 密钥</strong>（授权时直接选用您在「令牌管理」中手动创建的常规 API 令牌即可）。</p><ul><li><strong>MCP 服务地址</strong>：<code>{{base_url}}/mcp</code>（浏览器直接访问该地址也可查看本站 MCP 独立接入页与当前开放模型列表）。</li><li><strong>前置令牌</strong>：请先在控制台「令牌管理」中至少创建一个可用的常规 API 令牌，并确认站点已启用「MCP 服务」插件。</li></ul><hr/><h3>二、配置接入步骤</h3><ol><li><strong>进入插件管理</strong>：打开 <strong>豆包工作</strong> 桌面端，在左侧进入 <strong>「插件 · 技能 · 伙伴」</strong>，点击右上角 <strong>「+ 添加」→「新建自定义插件」</strong>。</li><li><strong>填写 MCP 服务器参数</strong>：<ul><li><strong>服务器名称</strong>：自定义名称（如 <code>SiteMCP</code>）</li><li><strong>传输类型</strong>：选择 <strong>HTTP</strong></li><li><strong>服务器 URL</strong>：粘贴上方 MCP 服务地址 <code>{{base_url}}/mcp</code></li><li><strong>自定义 Headers</strong>：<strong>保持留空</strong>（不要手动添加 <code>Authorization</code>）</li></ul></li><li><strong>完成 OAuth 登录授权</strong>：点击 <strong>「保存」</strong> 后，豆包工作会提示前往授权；点击授权并在弹出的本站页面选择当前账号在「令牌管理」中创建的可用 API 令牌即可完成绑定。</li><li><strong>在工作任务中调用</strong>：新建 <strong>「新工作任务」</strong>，将任务运行位置切换为 <strong>「本地电脑」</strong>（自定义 MCP 插件仅在本地电脑模式下生效），在输入框输入 <code>@</code> 或 <code>/</code> 选中刚添加的 MCP 服务即可开始使用。</li></ol><hr/><h3>三、常用指令与排查 (FAQ)</h3><ul><li><strong>常用示例</strong>：直接发送「列出当前可用的图片和视频模型」「查询当前账户余额」「帮我生成一张赛博朋克风格城市壁纸」。</li><li><strong>为什么在云电脑里看不到插件？</strong> 豆包工作的自定义 MCP 插件仅支持在 <strong>「本地电脑」</strong> 运行位置下调用，请先切换运行位置。</li><li><strong>授权页提示 401 或无法访问？</strong> 请确认本站为豆包工作客户端可访问的地址（线上建议配置公网 HTTPS 域名），且所绑定的 API 令牌处于启用状态。</li></ul>"#,
        sort_order: 95,
    },
    TokenMarketingPreset {
        title: "Grok Build",
        logo: "/assets/icons/lobe/grok.svg",
        call_url: "{{base_url}}/v1",
        image_text_tutorial: "",
        mcp_call_url: "{{base_url}}/mcp",
        mcp_image_text_tutorial: "",
        sort_order: 90,
    },
    TokenMarketingPreset {
        title: "Antigravity",
        logo: "/assets/icons/lobe/antigravity.svg",
        call_url: "",
        image_text_tutorial: "",
        mcp_call_url: "{{base_url}}/mcp",
        mcp_image_text_tutorial: r#"<h3>一、前置准备</h3><p>Google <strong>Antigravity</strong> 原生支持 <strong>Streamable HTTP</strong> 远程 MCP 服务器，配置后即可在智能体对话中自动发现并调用本站的聊天、生图、改图、视频、音频、向量及余额查询工具。</p><ol><li><strong>MCP 服务地址</strong>：复制上方 MCP 服务地址 <code>{{base_url}}/mcp</code>。</li><li><strong>API 令牌（API Key）</strong>：在当前「令牌管理」页面点击 <strong>「创建 API 令牌」</strong> 复制 <code>sk-</code> 密钥。</li></ol><hr/><h3>二、配置接入步骤</h3><ol><li><strong>打开 MCP 配置文件</strong>：在 Antigravity 界面右上角点击 <strong>「更多选项（...）」→「MCP Servers」→「Manage MCP Servers」→「View raw config」</strong> 打开 <code>mcp_config.json</code>（或直接编辑全局文件 <code>~/.gemini/antigravity/mcp_config.json</code> / <code>~/.gemini/config/mcp_config.json</code>）。</li><li><strong>添加本站 MCP 服务配置</strong>：在 <code>mcpServers</code> 中加入如下节点并保存（将 <code>sk-你的API令牌</code> 替换为真实密钥；兼容 <code>url</code> 与旧字段 <code>serverUrl</code>）：<pre>{
  "mcpServers": {
    "site-mcp": {
      "url": "{{base_url}}/mcp",
      "headers": {
        "Authorization": "Bearer sk-你的API令牌"
      }
    }
  }
}</pre></li><li><strong>刷新并验证工具加载</strong>：保存后回到 <strong>MCP Servers</strong> 面板点击 <strong>Refresh</strong>，看到 <code>site-mcp</code> 变为已连接并加载出 <code>chat</code>、<code>generate_image</code>、<code>edit_image</code>、<code>generate_video</code>、<code>generate_audio</code>、<code>embed</code>、<code>get_balance</code> 等工具即可直接在对话中调用。</li></ol><hr/><h3>三、常见问题排查 (FAQ)</h3><ul><li><strong>连接失败或提示协议不兼容？</strong> Antigravity 仅支持 <strong>Streamable HTTP</strong>（不支持旧版 HTTP+SSE），请确认 <code>url</code> 指向本站 <code>{{base_url}}/mcp</code> 而非 <code>/sse</code>。</li><li><strong>调用工具提示 401 / 403？</strong> 请确认请求头为 <code>Authorization: Bearer sk-...</code>、令牌已启用且未过期，并核实站点后台已开启「MCP 服务」插件且对当前用户等级开放。</li></ul>"#,
        sort_order: 88,
    },
    TokenMarketingPreset {
        title: "ChatGPT",
        logo: "/assets/icons/lobe/openai.svg",
        call_url: "",
        image_text_tutorial: "",
        mcp_call_url: "{{base_url}}/mcp",
        mcp_image_text_tutorial: r#"<h3>一、前置准备</h3><p>ChatGPT 支持通过 <strong>自定义 MCP 服务器（OAuth）</strong> 接入本站 MCP 服务，无需上架插件商店，也无需在 ChatGPT 中粘贴明文 API 密钥。</p><ul><li><strong>MCP 服务地址</strong>：<code>{{base_url}}/mcp</code></li><li><strong>公网 HTTPS 要求</strong>：ChatGPT 由 OpenAI 云端服务器发起连接，本站必须部署在公网可访问的 <strong>HTTPS</strong> 域名下（本地 <code>localhost</code> 无法连通）。</li></ul><hr/><h3>二、配置接入步骤</h3><ol><li><strong>打开插件/连接器页面</strong>：登录具备自定义 MCP 权限的 ChatGPT 账号，进入 <strong>设置 → 应用与连接器 / 插件页</strong>（或直接访问 <code>https://chatgpt.com/plugins</code>），点击右上角 <strong>「添加」→「添加自定义 MCP 服务器」</strong>。</li><li><strong>填写连接信息</strong>：<ul><li><strong>名称</strong>：自定义站点标识（建议使用字母/数字，如 <code>SiteMCP</code>）</li><li><strong>服务器 URL</strong>：填入 <code>{{base_url}}/mcp</code></li><li><strong>身份验证</strong>：选择 <strong>OAuth</strong>（无需填写 API Key，也无需展开高级 OAuth 配置）</li></ul></li><li><strong>确认授权</strong>：勾选 <strong>「我已了解，并希望继续」</strong> 后点击 <strong>「创建为插件」</strong>，页面会跳转至本站授权页，登录并确认授权即可完成绑定。</li><li><strong>在对话中调用</strong>：回到 ChatGPT 对话界面，在输入框键入 <code>@</code> 选择刚创建的 MCP 名称，直接描述需求即可（如「查询当前可用图片模型」「查看余额」「生成一张产品宣传图」）。</li></ol><hr/><h3>三、常见问题排查 (FAQ)</h3><ul><li><strong>创建时提示无法拉取元数据？</strong> 请确认本站已开启「MCP 服务」插件、公网 HTTPS 证书有效，且 Nginx 已将 <code>/mcp</code> 与 <code>/.well-known/oauth-*</code> 路由转发至后端。</li><li><strong>提示权限不足或余额不足？</strong> 请检查当前账号余额及用户等级是否在「MCP 服务」插件允许范围内。</li></ul>"#,
        sort_order: 85,
    },
    TokenMarketingPreset {
        title: "Cherry Studio",
        logo: "/assets/icons/lobe/cherrystudio.svg",
        call_url: "{{base_url}}/v1",
        image_text_tutorial: r#"<h3>一、前置准备</h3><p>Cherry Studio 支持添加自定义 OpenAI 兼容服务商，一次配置即可同步使用本站「模型广场」全部聊天、推理与多模态模型。</p><ol><li><strong>API 地址</strong>：复制上方 API 调用网址 <code>{{base_url}}/v1</code>（Cherry Studio 会自动拼接 <code>/chat/completions</code>，若界面提示自动补全 <code>/v1</code> 可直接填站点域名 <code>{{base_url}}</code>）。</li><li><strong>API 密钥</strong>：在当前「令牌管理」页面点击 <strong>「创建 API 令牌」</strong> 复制 <code>sk-</code> 密钥。</li></ol><hr/><h3>二、配置接入步骤</h3><ol><li><strong>添加自定义服务商</strong>：打开 Cherry Studio，点击左下角 <strong>「设置」→「模型服务」</strong>，点击底部 <strong>「+ 添加」</strong>，服务商类型选择 <strong>OpenAI</strong>，名称自定义（如 <code>本站中转</code>）。</li><li><strong>填写密钥与接口地址</strong>：<ul><li><strong>API 密钥</strong>：粘贴复制的 <code>sk-</code> 密钥；</li><li><strong>API 地址</strong>：填入 <code>{{base_url}}/v1</code>（预览地址应显示为 <code>{{base_url}}/v1/chat/completions</code>）。</li></ul></li><li><strong>拉取并勾选模型</strong>：点击下方 <strong>「管理」</strong> 自动拉取本站可用模型列表（或手动添加「模型广场」中的模型 ID），打开右上角服务商启用开关，回到主界面切换模型即可开始对话。</li></ol><hr/><h3>三、常见问题排查 (FAQ)</h3><ul><li><strong>检测连接报 404？</strong> 请核对预览完整路径是否为 <code>{{base_url}}/v1/chat/completions</code>，避免重复出现 <code>/v1/v1</code>。</li><li><strong>模型列表为空？</strong> 请确认所选令牌未限制模型白名单且账户状态正常。</li></ul>"#,
        mcp_call_url: "{{base_url}}/mcp",
        mcp_image_text_tutorial: r#"<h3>一、前置准备</h3><p>Cherry Studio 原生支持 <strong>Streamable HTTP</strong> 协议，可通过 API 令牌直连本站 MCP 服务，快速调用本站多模态生成与余额查询工具。</p><ol><li><strong>MCP 服务地址</strong>：复制上方 MCP 服务地址 <code>{{base_url}}/mcp</code>。</li><li><strong>API 令牌（API Key）</strong>：在当前「令牌管理」页面点击 <strong>「创建 API 令牌」</strong> 复制 <code>sk-</code> 密钥。</li></ol><hr/><h3>二、配置接入步骤</h3><ol><li><strong>打开 MCP 配置</strong>：启动 Cherry Studio 客户端，点击左下角 <strong>「设置」→「MCP 服务器」</strong>，点击右上角 <strong>「添加服务器」</strong>。</li><li><strong>填写服务器参数</strong>：<ul><li><strong>名称</strong>：自定义名称（如 <code>本站 MCP 服务</code>）</li><li><strong>类型</strong>：选择 <strong>可流式传输的 HTTP（streamableHttp）</strong></li><li><strong>URL</strong>：填入 <code>{{base_url}}/mcp</code></li><li><strong>请求头（Headers）</strong>：填入 <code>Authorization=Bearer sk-你的API令牌</code></li></ul></li><li><strong>启用并校验工具</strong>：点击 <strong>「保存」</strong> 后打开该服务器右上角的 <strong>启用开关</strong>，指示灯变绿即可在「工具」页签中看到自动加载的 <code>chat</code>、<code>generate_image</code>、<code>edit_image</code>、<code>generate_video</code>、<code>generate_audio</code>、<code>embed</code>、<code>get_balance</code> 等工具。</li><li><strong>对话中开启使用</strong>：回到任意助手对话框，在输入框下方工具栏点击 <strong>MCP 图标</strong> 勾选该服务器，即可通过自然语言直接触发调用。</li></ol><hr/><h3>三、常见问题排查 (FAQ)</h3><ul><li><strong>连接报 401 Unauthorized？</strong> 请检查请求头键名是否为 <code>Authorization</code>，值是否以 <code>Bearer </code>（含空格）开头，且令牌未过期、未被禁用。</li><li><strong>连接报 405 或协议错误？</strong> 请确认「类型」选择的是 <strong>streamableHttp（可流式传输的 HTTP）</strong>，而非旧版 SSE 模式。</li></ul>"#,
        sort_order: 80,
    },
    TokenMarketingPreset {
        title: "Claude Code",
        logo: "/assets/icons/lobe/claudecode.svg",
        call_url: "{{base_url}}",
        image_text_tutorial: r#"<h3>一、前置准备</h3><p>本站原生兼容 Anthropic <code>/v1/messages</code> 协议，可直接将 Claude Code 终端智能体接入本站 Claude 系列模型。</p><ol><li><strong>Anthropic Base URL</strong>：使用上方 API 调用网址 <code>{{base_url}}</code>（Claude Code 会自动在末尾追加 <code>/v1/messages</code>，请勿重复填 <code>/v1</code>）。</li><li><strong>API 令牌</strong>：在当前「令牌管理」页面创建并复制 <code>sk-</code> 密钥。</li></ol><hr/><h3>二、配置接入步骤</h3><h4>方式一：写入 <code>~/.claude/settings.json</code>（推荐，长期生效）</h4><pre>{
  "env": {
    "ANTHROPIC_BASE_URL": "{{base_url}}",
    "ANTHROPIC_AUTH_TOKEN": "sk-你的API令牌"
  }
}</pre><h4>方式二：终端临时环境变量启动</h4><pre>export ANTHROPIC_BASE_URL="{{base_url}}"
export ANTHROPIC_AUTH_TOKEN="sk-你的API令牌"
claude</pre><p>如需指定默认模型，可在 <code>env</code> 中补充 <code>"ANTHROPIC_MODEL": "claude-sonnet-4-5"</code>（模型 ID 以本站「模型广场」为准）。</p><hr/><h3>三、常见问题排查 (FAQ)</h3><ul><li><strong>请求报 404 Not Found？</strong> 请检查 <code>ANTHROPIC_BASE_URL</code> 末尾不要多写 <code>/v1</code> 或斜杠，直接填写 <code>{{base_url}}</code> 即可。</li><li><strong>提示 401 或模型无权限？</strong> 请确认令牌启用、余额充足，且站点已上架对应 Claude 模型。</li></ul>"#,
        mcp_call_url: "{{base_url}}/mcp",
        mcp_image_text_tutorial: r#"<h3>一、前置准备</h3><p>Claude Code 原生支持远程 <strong>HTTP（Streamable HTTP）</strong> MCP 服务器，一行命令即可将本站的多模态生图、改图、视频、音频、向量及余额查询能力接入终端智能体。</p><ol><li><strong>MCP 服务地址</strong>：<code>{{base_url}}/mcp</code></li><li><strong>API 令牌</strong>：在当前「令牌管理」页面创建并复制 <code>sk-</code> 开头的密钥。</li></ol><hr/><h3>二、配置接入步骤</h3><h4>方式一：命令行一键添加（推荐）</h4><p>在终端中运行以下命令（将 <code>sk-你的API令牌</code> 替换为真实密钥；<code>--scope user</code> 表示全局生效）：</p><pre>claude mcp add --transport http --scope user \
  --header "Authorization: Bearer sk-你的API令牌" \
  site-mcp {{base_url}}/mcp</pre><h4>方式二：写入项目 <code>.mcp.json</code></h4><p>如需随团队项目共享配置，可在项目根目录创建 <code>.mcp.json</code>：</p><pre>{
  "mcpServers": {
    "site-mcp": {
      "type": "http",
      "url": "{{base_url}}/mcp",
      "headers": {
        "Authorization": "Bearer sk-你的API令牌"
      }
    }
  }
}</pre><h4>验证连接</h4><p>运行 <code>claude mcp list</code> 或在 Claude Code 会话中输入 <code>/mcp</code>，看到 <code>site-mcp</code> 显示已连接并列出全部工具即接入成功。</p><hr/><h3>三、常见问题排查 (FAQ)</h3><ul><li><strong>提示认证失败（401）？</strong> 请确认 <code>Authorization</code> 请求头格式为 <code>Bearer sk-...</code> 且密钥未受限或过期。</li><li><strong>工具列表中看不到某个模型？</strong> 本站 MCP 自动同步您当前账号与令牌权限下所有已上架且启用的模型，可在「模型广场」核对可用模型 ID。</li></ul>"#,
        sort_order: 75,
    },
    TokenMarketingPreset {
        title: "TRAE",
        logo: "/assets/icons/lobe/trae.svg",
        call_url: "{{base_url}}/v1",
        image_text_tutorial: r#"<h3>一、前置准备</h3><p>TRAE IDE 支持接入自定义 OpenAI 兼容模型，配置后可在 Chat 与 Builder 模式中调用本站各类对话与编程模型。</p><ol><li><strong>API Base URL</strong>：复制上方 API 调用网址 <code>{{base_url}}/v1</code>。</li><li><strong>API 令牌</strong>：在当前「令牌管理」页面创建并复制 <code>sk-</code> 密钥。</li><li><strong>模型 ID</strong>：前往「模型广场」复制所需调用的模型名称。</li></ol><hr/><h3>二、配置接入步骤</h3><ol><li><strong>进入模型管理</strong>：打开 TRAE 客户端，在右侧 AI 侧栏右上角点击 <strong>「设置（齿轮图标）」→「模型」</strong>。</li><li><strong>添加自定义模型</strong>：点击 <strong>「+ 添加模型」</strong>，服务商选择 <strong>OpenAI 兼容 / 自定义</strong>：<ul><li><strong>Base URL / 接口地址</strong>：填入 <code>{{base_url}}/v1</code></li><li><strong>API Key</strong>：粘贴复制的 <code>sk-</code> 密钥</li><li><strong>模型名称（Model ID）</strong>：粘贴「模型广场」中的完整模型 ID</li></ul></li><li><strong>保存并切换使用</strong>：保存后回到 AI 对话框底部模型选择器，切换至刚添加的自定义模型即可开始编程协作。</li></ol><hr/><h3>三、常见问题排查 (FAQ)</h3><ul><li><strong>对话报错 404？</strong> 部分版本的 TRAE 自定义接口需填完整地址 <code>{{base_url}}/v1/chat/completions</code>，如填 <code>/v1</code> 报 404 请补全后缀重试。</li><li><strong>提示 401 Unauthorized？</strong> 请确认 API 令牌处于启用状态且余额充足。</li></ul>"#,
        mcp_call_url: "{{base_url}}/mcp",
        mcp_image_text_tutorial: r#"<h3>一、前置准备</h3><p>TRAE IDE 支持通过 <strong>Streamable HTTP</strong> 接入远程 MCP 服务，配置完成后即可在 Builder 或自定义智能体中直接调用本站多模态生成与查询工具。</p><ol><li><strong>MCP 服务地址</strong>：复制上方 MCP 服务地址 <code>{{base_url}}/mcp</code>。</li><li><strong>API 令牌</strong>：在当前「令牌管理」页面创建并复制 <code>sk-</code> 密钥。</li></ol><hr/><h3>二、配置接入步骤</h3><ol><li><strong>进入 MCP 设置</strong>：打开 TRAE 客户端，在右侧 AI 对话面板右上角点击 <strong>「设置（齿轮图标）」→「MCP」</strong>。</li><li><strong>手动添加 JSON 配置</strong>：点击 <strong>「+ 添加」→「手动添加」</strong>，将下方配置粘贴进编辑器（将 <code>sk-你的API令牌</code> 替换为实际密钥）：<pre>{
  "mcpServers": {
    "site-mcp": {
      "type": "streamableHttp",
      "url": "{{base_url}}/mcp",
      "headers": {
        "Authorization": "Bearer sk-你的API令牌"
      }
    }
  }
}</pre></li><li><strong>保存并启用</strong>：点击确认保存，等待状态栏显示 <strong>已连接</strong> 并自动拉取工具列表。</li><li><strong>在智能体中使用</strong>：在 Builder 模式或自定义智能体的工具配置中勾选 <code>site-mcp</code>，即可直接在对话框中下达生图、视频、音频、向量或余额查询指令。</li></ol><hr/><h3>三、常见问题排查 (FAQ)</h3><ul><li><strong>提示连接失败或超时？</strong> 请核对 <code>url</code> 末尾为 <code>/mcp</code>（不要误填 <code>/v1</code>），且本机网络能够正常访问该站点地址。</li><li><strong>提示 401 或 403？</strong> 请确认 API 令牌处于启用状态，且后台已开启「MCP 服务」插件并对当前用户等级开放。</li></ul>"#,
        sort_order: 70,
    },
    TokenMarketingPreset {
        title: "DeepSeek Harness",
        logo: "/assets/icons/lobe/deepseek.svg",
        call_url: "",
        image_text_tutorial: "",
        mcp_call_url: "{{base_url}}/mcp",
        mcp_image_text_tutorial: r#"<h3>一、前置准备</h3><p>DeepSeek Harness 通过官方内置插件 <code>@deepseek-ai/dsh-mcp-client</code> 以 <strong>Streamable HTTP + Bearer 密钥</strong> 连接本站 MCP 服务。</p><ol><li><strong>MCP 服务地址</strong>：<code>{{base_url}}/mcp</code></li><li><strong>获取密钥或现成片段</strong>：在当前「令牌管理」页面创建并复制 <code>sk-</code> 令牌，或直接访问 <code>{{base_url}}/mcp#harness</code> 选择已有令牌后一键复制完整 YAML 配置。</li></ol><hr/><h3>二、配置接入步骤</h3><ol><li><strong>打开配置文件</strong>：在 DeepSeek Harness 左侧进入 <strong>「设置」→「内置插件」</strong>，点击右上角 <strong>「打开配置文件」</strong>（<code>cordis.patch.yml</code>）。</li><li><strong>在文件末尾追加 <code>insert</code> 片段</strong>：保留原有内容不变，将以下 YAML 追加到文件末尾（将 <code>sk-你的API令牌</code> 替换为实际密钥）：<pre>- insert:
    - id: mcp-site
      name: "@deepseek-ai/dsh-mcp-client"
      config:
        serverName: SiteMCP
        transport: streamable-http
        url: {{base_url}}/mcp
        headers:
          Authorization: "Bearer sk-你的API令牌"</pre></li><li><strong>保存热重载</strong>：保存 <code>cordis.patch.yml</code> 后客户端会自动热重载并注册 MCP 工具，工具命名格式为 <code>mcp__SiteMCP__list_image_models</code>、<code>mcp__SiteMCP__generate_image</code>、<code>mcp__SiteMCP__get_balance</code> 等。</li></ol><hr/><h3>三、常见问题排查 (FAQ)</h3><ul><li><strong>保存后插件未生效？</strong> 请确认新增片段包裹在 <code>- insert:</code> 列表下，不要写成直接覆盖已有 <code>- id:</code> 的同形配置，否则会被 Harness 跳过。</li><li><strong>调用报 401 Unauthorized？</strong> 请检查 <code>Authorization</code> 行缩进与引号格式，确认密钥处于启用状态且账户余额充足。</li></ul>"#,
        sort_order: 60,
    },
];

async fn upsert_preset_non_destructive(
    pool: &sqlx::Pool<sqlx::Postgres>,
    preset: &TokenMarketingPreset,
    now: &DbTs,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO token_marketing_items (title, logo, call_url, description, video_tutorial, image_text_tutorial, mcp_call_url, mcp_video_tutorial, mcp_image_text_tutorial, sort_order, is_active, created_at, updated_at) \
         SELECT $1, $2, $3, '', '', $4, $5, '', $6, $7, 1, $8, $8 \
         WHERE NOT EXISTS (SELECT 1 FROM token_marketing_items WHERE LOWER(title) = LOWER($1))",
    )
    .bind(preset.title)
    .bind(preset.logo)
    .bind(preset.call_url)
    .bind(preset.image_text_tutorial)
    .bind(preset.mcp_call_url)
    .bind(preset.mcp_image_text_tutorial)
    .bind(preset.sort_order)
    .bind(now)
    .execute(pool)
    .await?;

    // 对已存在的预设条目，仅在对应对接模式为空时幂等补全，绝不覆盖管理员已有配置
    if !preset.call_url.is_empty() || !preset.image_text_tutorial.is_empty() {
        sqlx::query(
            "UPDATE token_marketing_items SET call_url = $2, image_text_tutorial = $3, updated_at = $4 \
             WHERE LOWER(title) = LOWER($1) AND call_url = '' AND image_text_tutorial = ''",
        )
        .bind(preset.title)
        .bind(preset.call_url)
        .bind(preset.image_text_tutorial)
        .bind(now)
        .execute(pool)
        .await?;
    }

    if !preset.mcp_call_url.is_empty() || !preset.mcp_image_text_tutorial.is_empty() {
        sqlx::query(
            "UPDATE token_marketing_items SET mcp_call_url = $2, mcp_image_text_tutorial = $3, updated_at = $4 \
             WHERE LOWER(title) = LOWER($1) AND mcp_call_url = '' AND mcp_image_text_tutorial = ''",
        )
        .bind(preset.title)
        .bind(preset.mcp_call_url)
        .bind(preset.mcp_image_text_tutorial)
        .bind(now)
        .execute(pool)
        .await?;
    }

    Ok(())
}

/// 增量迁移用：先将历史误写入 API 列的 `/mcp` 记录迁至 MCP 列，再幂等写入/补全双模式预设（不覆盖已有配置）
pub async fn seed_dual_mode_presets(pool: &sqlx::Pool<sqlx::Postgres>) -> anyhow::Result<()> {
    sqlx::query(
        "UPDATE token_marketing_items \
         SET mcp_call_url = call_url, \
             mcp_video_tutorial = video_tutorial, \
             mcp_image_text_tutorial = image_text_tutorial, \
             call_url = '', \
             video_tutorial = '', \
             image_text_tutorial = '' \
         WHERE LOWER(TRIM(call_url)) = '{{base_url}}/mcp' \
           AND mcp_call_url = '' \
           AND mcp_image_text_tutorial = ''",
    )
    .execute(pool)
    .await?;

    let now = DbTs::now();
    for preset in DEFAULT_PRESETS {
        upsert_preset_non_destructive(pool, preset, &now).await?;
    }
    Ok(())
}

/// 增量迁移：原 Cursor 已更名为 Grok Build；将库内 Grok 更名为 Grok Build 并无损合并后删除 Cursor。
pub async fn migrate_cursor_to_grok_build(pool: &sqlx::Pool<sqlx::Postgres>) -> anyhow::Result<()> {
    let now = DbTs::now();

    sqlx::query(
        "UPDATE token_marketing_items
         SET title = 'Grok Build',
             logo = '/assets/icons/lobe/grok.svg',
             call_url = CASE WHEN TRIM(call_url) = '' THEN '{{base_url}}/v1' ELSE call_url END,
             mcp_call_url = CASE WHEN TRIM(mcp_call_url) = '' THEN '{{base_url}}/mcp' ELSE mcp_call_url END,
             updated_at = $1
         WHERE LOWER(TRIM(title)) = 'grok'
           AND NOT EXISTS (SELECT 1 FROM token_marketing_items WHERE LOWER(TRIM(title)) = 'grok build')",
    )
    .bind(&now)
    .execute(pool)
    .await?;

    sqlx::query(
        "UPDATE token_marketing_items
         SET title = 'Grok Build',
             logo = '/assets/icons/lobe/grok.svg',
             call_url = CASE WHEN TRIM(call_url) = '' THEN '{{base_url}}/v1' ELSE call_url END,
             mcp_call_url = CASE WHEN TRIM(mcp_call_url) = '' THEN '{{base_url}}/mcp' ELSE mcp_call_url END,
             updated_at = $1
         WHERE LOWER(TRIM(title)) = 'cursor'
           AND NOT EXISTS (SELECT 1 FROM token_marketing_items WHERE LOWER(TRIM(title)) = 'grok build')",
    )
    .bind(&now)
    .execute(pool)
    .await?;

    sqlx::query(
        "UPDATE token_marketing_items AS gb
         SET call_url = CASE WHEN TRIM(gb.call_url) = '' AND TRIM(c.call_url) <> '' THEN c.call_url ELSE gb.call_url END,
             video_tutorial = CASE WHEN TRIM(gb.video_tutorial) = '' AND TRIM(c.video_tutorial) <> '' THEN c.video_tutorial ELSE gb.video_tutorial END,
             mcp_call_url = CASE WHEN TRIM(gb.mcp_call_url) = '' AND TRIM(c.mcp_call_url) <> '' THEN c.mcp_call_url ELSE gb.mcp_call_url END,
             mcp_video_tutorial = CASE WHEN TRIM(gb.mcp_video_tutorial) = '' AND TRIM(c.mcp_video_tutorial) <> '' THEN c.mcp_video_tutorial ELSE gb.mcp_video_tutorial END,
             sort_order = GREATEST(gb.sort_order, c.sort_order),
             updated_at = $1
         FROM (
             SELECT call_url, video_tutorial, mcp_call_url, mcp_video_tutorial, sort_order
             FROM token_marketing_items
             WHERE LOWER(TRIM(title)) = 'cursor'
             ORDER BY id ASC
             LIMIT 1
         ) AS c
         WHERE LOWER(TRIM(gb.title)) = 'grok build'",
    )
    .bind(&now)
    .execute(pool)
    .await?;

    sqlx::query("DELETE FROM token_marketing_items WHERE LOWER(TRIM(title)) = 'cursor'")
        .execute(pool)
        .await?;

    Ok(())
}

async fn ensure_preset_seeded(state: &Arc<AppState>) {
    if PRESET_CHECKED.load(Ordering::Relaxed) {
        return;
    }
    let count: i64 = sqlx::query_scalar("SELECT COUNT(1) FROM token_marketing_items")
        .fetch_one(&state.db.pool)
        .await
        .unwrap_or(-1);
    if count == 0 {
        let now = DbTs::now();
        for preset in DEFAULT_PRESETS {
            let _ = upsert_preset_non_destructive(&state.db.pool, preset, &now).await;
        }
    }
    if count >= 0 {
        PRESET_CHECKED.store(true, Ordering::Relaxed);
    }
}

pub async fn list_admin_items(
    State(state): State<Arc<AppState>>,
) -> AppResult<Json<serde_json::Value>> {
    ensure_preset_seeded(&state).await;
    let enabled = is_token_marketing_enabled(&state).await;
    let cloud_store = crate::relay::tos_persist::load_system_object_store(&state).await;
    let cloud_storage_configured = cloud_store.is_some();
    let cloud_storage_provider = cloud_store.as_ref().map(|s| s.provider()).unwrap_or("");

    let items: Vec<TokenMarketingItem> = sqlx::query_as(
        &state.db.format_query(
            "SELECT * FROM token_marketing_items ORDER BY sort_order DESC, id ASC",
        ),
    )
    .fetch_all(&state.db.pool)
    .await?;

    Ok(Json(json!({
        "success": true,
        "enabled": enabled,
        "cloud_storage_configured": cloud_storage_configured,
        "cloud_storage_provider": cloud_storage_provider,
        "data": items
    })))
}

pub async fn update_settings(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<UpdateTokenMarketingSettingsReq>,
) -> AppResult<Json<serde_json::Value>> {
    let val = if payload.enabled { "true" } else { "false" };
    sqlx::query(
        &state.db.format_query(
            "INSERT INTO settings (key, value) VALUES (?, ?) ON CONFLICT(key) DO UPDATE SET value = EXCLUDED.value",
        ),
    )
    .bind(TOKEN_MARKETING_ENABLED_KEY)
    .bind(val)
    .execute(&state.db.pool)
    .await?;

    Ok(Json(json!({
        "success": true,
        "enabled": payload.enabled,
        "message": if payload.enabled { "已开启令牌营销展示" } else { "已关闭令牌营销展示" }
    })))
}

pub async fn list_public_items(
    State(state): State<Arc<AppState>>,
) -> AppResult<Json<serde_json::Value>> {
    if !is_token_marketing_enabled(&state).await {
        return Ok(Json(json!({
            "success": true,
            "enabled": false,
            "data": []
        })));
    }

    ensure_preset_seeded(&state).await;

    let items: Vec<TokenMarketingItem> = sqlx::query_as(
        &state.db.format_query(
            "SELECT * FROM token_marketing_items WHERE is_active = 1 ORDER BY sort_order DESC, id ASC",
        ),
    )
    .fetch_all(&state.db.pool)
    .await?;

    Ok(Json(json!({
        "success": true,
        "enabled": true,
        "data": items
    })))
}

pub async fn create_item(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<CreateTokenMarketingReq>,
) -> AppResult<Json<serde_json::Value>> {
    let title = payload.title.trim().to_string();
    if title.is_empty() {
        return Err(AppError::BadRequest("软件名称标题不能为空".to_string()));
    }

    let logo = payload.logo.unwrap_or_default().trim().to_string();
    let call_url = payload.call_url.unwrap_or_default().trim().to_string();
    let description = payload.description.unwrap_or_default();
    let video_tutorial = payload
        .video_tutorial
        .unwrap_or_default()
        .trim()
        .to_string();
    let image_text_tutorial = payload.image_text_tutorial.unwrap_or_default();
    let mcp_call_url = payload.mcp_call_url.unwrap_or_default().trim().to_string();
    let mcp_video_tutorial = payload
        .mcp_video_tutorial
        .unwrap_or_default()
        .trim()
        .to_string();
    let mcp_image_text_tutorial = payload.mcp_image_text_tutorial.unwrap_or_default();
    let sort_order = payload.sort_order.unwrap_or(0);
    let is_active = payload.is_active.unwrap_or(1);
    let now = DbTs::now();

    let item: TokenMarketingItem = sqlx::query_as(
        &state.db.format_query(
            "INSERT INTO token_marketing_items (title, logo, call_url, description, video_tutorial, image_text_tutorial, mcp_call_url, mcp_video_tutorial, mcp_image_text_tutorial, sort_order, is_active, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?) RETURNING *",
        ),
    )
    .bind(&title)
    .bind(&logo)
    .bind(&call_url)
    .bind(&description)
    .bind(&video_tutorial)
    .bind(&image_text_tutorial)
    .bind(&mcp_call_url)
    .bind(&mcp_video_tutorial)
    .bind(&mcp_image_text_tutorial)
    .bind(sort_order)
    .bind(is_active)
    .bind(&now)
    .bind(&now)
    .fetch_one(&state.db.pool)
    .await?;

    Ok(Json(json!({
        "success": true,
        "message": "创建成功",
        "data": item
    })))
}

pub async fn update_item(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i64>,
    Json(payload): Json<UpdateTokenMarketingReq>,
) -> AppResult<Json<serde_json::Value>> {
    let current: TokenMarketingItem = sqlx::query_as(
        &state
            .db
            .format_query("SELECT * FROM token_marketing_items WHERE id = ?"),
    )
    .bind(id)
    .fetch_optional(&state.db.pool)
    .await?
    .ok_or_else(|| AppError::NotFound("记录不存在".to_string()))?;

    let title = match payload.title {
        Some(t) => {
            let trimmed = t.trim().to_string();
            if trimmed.is_empty() {
                return Err(AppError::BadRequest("软件名称标题不能为空".to_string()));
            }
            trimmed
        }
        None => current.title,
    };
    let logo = payload
        .logo
        .map(|s| s.trim().to_string())
        .unwrap_or(current.logo);
    let call_url = payload
        .call_url
        .map(|s| s.trim().to_string())
        .unwrap_or(current.call_url);
    let description = payload.description.unwrap_or(current.description);
    let video_tutorial = payload
        .video_tutorial
        .map(|s| s.trim().to_string())
        .unwrap_or(current.video_tutorial);
    let image_text_tutorial = payload
        .image_text_tutorial
        .unwrap_or(current.image_text_tutorial);
    let mcp_call_url = payload
        .mcp_call_url
        .map(|s| s.trim().to_string())
        .unwrap_or(current.mcp_call_url);
    let mcp_video_tutorial = payload
        .mcp_video_tutorial
        .map(|s| s.trim().to_string())
        .unwrap_or(current.mcp_video_tutorial);
    let mcp_image_text_tutorial = payload
        .mcp_image_text_tutorial
        .unwrap_or(current.mcp_image_text_tutorial);
    let sort_order = payload.sort_order.unwrap_or(current.sort_order);
    let is_active = payload.is_active.unwrap_or(current.is_active);
    let now = DbTs::from_utc(Utc::now());

    let updated: TokenMarketingItem = sqlx::query_as(
        &state.db.format_query(
            "UPDATE token_marketing_items SET title = ?, logo = ?, call_url = ?, description = ?, video_tutorial = ?, image_text_tutorial = ?, mcp_call_url = ?, mcp_video_tutorial = ?, mcp_image_text_tutorial = ?, sort_order = ?, is_active = ?, updated_at = ? WHERE id = ? RETURNING *",
        ),
    )
    .bind(&title)
    .bind(&logo)
    .bind(&call_url)
    .bind(&description)
    .bind(&video_tutorial)
    .bind(&image_text_tutorial)
    .bind(&mcp_call_url)
    .bind(&mcp_video_tutorial)
    .bind(&mcp_image_text_tutorial)
    .bind(sort_order)
    .bind(is_active)
    .bind(&now)
    .bind(id)
    .fetch_one(&state.db.pool)
    .await?;

    Ok(Json(json!({
        "success": true,
        "message": "更新成功",
        "data": updated
    })))
}

pub async fn delete_item(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i64>,
) -> AppResult<Json<serde_json::Value>> {
    sqlx::query(
        &state
            .db
            .format_query("DELETE FROM token_marketing_items WHERE id = ?"),
    )
    .bind(id)
    .execute(&state.db.pool)
    .await?;

    Ok(Json(json!({
        "success": true,
        "message": "删除成功"
    })))
}

/// 上传令牌营销的 Logo 图片、图文教程插图或视频教程文件
/// 可选字段 `target`：`local`（保存至本地服务器）/ `cloud`（上传至站点对象存储）/ 缺省或 `auto`（优先云端，未配置回退本地）
pub async fn upload_media(
    State(state): State<Arc<AppState>>,
    mut multipart: Multipart,
) -> AppResult<Json<serde_json::Value>> {
    let mut target = String::new();
    let mut file_data = None;

    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|e| AppError::BadRequest(format!("读取上传字段失败: {}", e)))?
    {
        match field.name() {
            Some("target") => {
                target = field
                    .text()
                    .await
                    .map_err(|e| AppError::BadRequest(format!("读取上传目标失败: {}", e)))?
                    .trim()
                    .to_ascii_lowercase();
            }
            Some("file") => {
                let orig_name = field.file_name().unwrap_or("upload.bin").to_string();
                let content_type = field
                    .content_type()
                    .unwrap_or("application/octet-stream")
                    .to_string();
                let bytes = field
                    .bytes()
                    .await
                    .map_err(|e| AppError::BadRequest(format!("读取文件流失败: {}", e)))?;
                file_data = Some((orig_name, content_type, bytes));
            }
            _ => {}
        }
    }

    let Some((orig_name, content_type, bytes)) = file_data else {
        return Err(AppError::BadRequest("未找到上传文件字段 file".to_string()));
    };

    let use_cloud = match target.as_str() {
        "" | "auto" => None,
        "local" => Some(false),
        "cloud" => Some(true),
        _ => {
            return Err(AppError::BadRequest(
                "不支持的上传存储目标，仅支持 local、cloud 或 auto".to_string(),
            ));
        }
    };

    if bytes.is_empty() {
        return Err(AppError::BadRequest("上传文件为空".to_string()));
    }

    let is_image = content_type.starts_with("image/");
    let is_video = content_type.starts_with("video/");
    if !is_image && !is_video {
        return Err(AppError::BadRequest(
            "仅支持上传图片（PNG/JPG/GIF/WebP）或视频（MP4/WebM/MOV）文件".to_string(),
        ));
    }
    if is_image && bytes.len() > 10 * 1024 * 1024 {
        return Err(AppError::BadRequest("图片大小不能超过 10MB".to_string()));
    }
    if is_video && bytes.len() > 100 * 1024 * 1024 {
        return Err(AppError::BadRequest("视频大小不能超过 100MB".to_string()));
    }

    let (safe_mime, ext) = if is_image {
        sniff_marketing_image(&bytes).ok_or_else(|| {
            AppError::BadRequest(
                "图片文件内容校验失败，仅支持 PNG、JPG、GIF 或 WebP 格式".to_string(),
            )
        })?
    } else {
        sniff_marketing_video(&bytes, &orig_name).ok_or_else(|| {
            AppError::BadRequest(
                "视频文件内容校验失败，仅支持 MP4、WebM 或 MOV 格式".to_string(),
            )
        })?
    };

    let unique_name = format!(
        "token_marketing_{}_{}.{}",
        Utc::now().timestamp_millis(),
        &uuid::Uuid::new_v4().simple().to_string()[..8],
        ext
    );

    // 按上传目标路由：cloud 强制云端（未配置报错）、local 强制本地服务器、缺省/auto 优先云端未配置回退本地
    if use_cloud != Some(false) {
        if let Some(store) = crate::relay::tos_persist::load_system_object_store(&state).await {
            let object_key = store.site_key(SiteFolder::Settings, &unique_name);
            let file_url = store
                .upload_file(&object_key, bytes.to_vec(), safe_mime, None)
                .await
                .map_err(|e| AppError::Internal(format!("上传至对象存储失败: {}", e)))?;

            return Ok(Json(json!({
                "success": true,
                "url": file_url,
                "key": object_key,
                "storage": "cloud",
                "provider": store.provider(),
            })));
        }
        if use_cloud == Some(true) {
            return Err(AppError::BadRequest(
                "站点尚未配置对象存储，请先在「站点设置 → 存储设置」完成配置".to_string(),
            ));
        }
    }

    let dir = std::path::Path::new(&state.config.assets_dir).join("token-marketing");
    tokio::fs::create_dir_all(&dir)
        .await
        .map_err(|e| AppError::Internal(format!("创建本地资源目录失败: {}", e)))?;
    let file_path = dir.join(&unique_name);
    tokio::fs::write(&file_path, &bytes)
        .await
        .map_err(|e| AppError::Internal(format!("保存本地文件失败: {}", e)))?;

    Ok(Json(json!({
        "success": true,
        "url": format!("/assets/token-marketing/{}", unique_name),
        "storage": "local",
    })))
}

fn sniff_marketing_image(data: &[u8]) -> Option<(&'static str, &'static str)> {
    if data.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some(("image/jpeg", "jpg"))
    } else if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some(("image/png", "png"))
    } else if data.starts_with(b"GIF87a") || data.starts_with(b"GIF89a") {
        Some(("image/gif", "gif"))
    } else if data.len() >= 12 && &data[..4] == b"RIFF" && &data[8..12] == b"WEBP" {
        Some(("image/webp", "webp"))
    } else {
        None
    }
}

fn sniff_marketing_video(data: &[u8], orig_name: &str) -> Option<(&'static str, &'static str)> {
    let raw_ext = std::path::Path::new(orig_name)
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase());
    if let Some(ref e) = raw_ext {
        if !matches!(e.as_str(), "mp4" | "webm" | "mov") {
            return None;
        }
    }
    if data.len() >= 12 && &data[4..8] == b"ftyp" {
        if raw_ext.as_deref() == Some("mov") || &data[8..12] == b"qt  " {
            Some(("video/quicktime", "mov"))
        } else if raw_ext.as_deref() != Some("webm") {
            Some(("video/mp4", "mp4"))
        } else {
            None
        }
    } else if data.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]) && raw_ext.as_deref() != Some("mp4") && raw_ext.as_deref() != Some("mov") {
        Some(("video/webm", "webm"))
    } else {
        None
    }
}

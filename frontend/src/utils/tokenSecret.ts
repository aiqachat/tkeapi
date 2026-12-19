/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import request, { adminRequest } from './request';

export interface SensitiveGuardCredential {
  totpCode?: string;
  adminPassword?: string;
}

/** 构造敏感操作 / 取密守卫请求头（支持 2FA 动态码与未绑 2FA 时的管理员密码兜底） */
export function buildSensitiveGuardHeaders(
  cred?: SensitiveGuardCredential,
): Record<string, string> | undefined {
  const headers: Record<string, string> = {};
  const totp = cred?.totpCode?.trim();
  const pwd = cred?.adminPassword;
  if (totp) headers['X-Totp-Code'] = totp;
  if (pwd && pwd.trim()) headers['X-Admin-Password'] = pwd;
  return Object.keys(headers).length > 0 ? headers : undefined;
}

/**
 * 按需单条拉取当前用户自有 API 令牌明文（不走列表、不持久化缓存）：
 * - 后端强制校验登录态、归属与工作空间一致、防批量限流，并触发 2FA 或管理员密码门禁；
 * - 跳过全局错误弹窗，由调用方按错误类型拉起核验弹窗或展示提示。
 */
/** 向当前账号已绑定的手机号或邮箱发送复制/展示密钥验证码。 */
export async function sendTokenSecretCode(isAdmin = false): Promise<{
  satisfied?: boolean;
  channel?: 'sms' | 'email';
  target_masked?: string;
}> {
  const client = isAdmin ? adminRequest : request;
  return (await client.post('/tokens/secret-code', {}, {
    skipErrorHandler: true,
  } as Record<string, unknown>)) as {
    satisfied?: boolean;
    channel?: 'sms' | 'email';
    target_masked?: string;
  };
}

export async function fetchTokenPlainKey(
  tokenId: number,
  credOrCode?: string | SensitiveGuardCredential,
  isAdmin = false,
): Promise<string> {
  const cred: SensitiveGuardCredential | undefined =
    typeof credOrCode === 'string'
      ? { totpCode: credOrCode }
      : credOrCode;
  const payload: Record<string, string> = {};
  if (cred?.totpCode?.trim()) payload.totp_code = cred.totpCode.trim();
  const client = isAdmin ? adminRequest : request;
  const resp = (await client.post(`/tokens/${tokenId}/plain`, payload, {
    headers: buildSensitiveGuardHeaders(cred),
    skipErrorHandler: true,
  } as Record<string, unknown>)) as unknown as { token_key?: string };
  const plain = (resp?.token_key || '').trim();
  if (!plain) {
    throw new Error('未能获取到完整 API 密钥');
  }
  return plain;
}

/**
 * 按需单条拉取系统设置中的脱敏密钥明文（走对应模块写权限 + 管理员安全守卫，免验期内直接返回）。
 */
export async function fetchSettingPlainSecret(
  params: { section: string; field: string; sub_key?: string },
  cred?: SensitiveGuardCredential,
): Promise<string> {
  const resp = (await adminRequest.post('/settings/reveal-secret', params, {
    headers: buildSensitiveGuardHeaders(cred),
    skipErrorHandler: true,
  } as Record<string, unknown>)) as unknown as { value?: string };
  return String(resp?.value ?? '');
}

/**
 * 解析单条取密 / 敏感操作接口返回的安全门禁错误，返回标准分类与去掉前缀后的友好提示文案。
 */
export function parseTotpGuardError(err: unknown): {
  kind: 'require_totp' | 'require_admin_password' | 'require_setup' | 'require_bind' | 'require_contact' | 'other';
  message: string;
  channel?: 'sms' | 'email';
  target?: string;
  isServerError?: boolean;
} {
  const e = err as {
    response?: { status?: number; data?: { error?: { message?: string } | string; message?: string } | string };
    message?: string;
  };
  const status = e?.response?.status;
  const data = e?.response?.data;
  const raw =
    (typeof data === 'object' && data !== null
      ? (typeof data.error === 'object' && data.error !== null ? data.error.message : undefined) ||
        data.message ||
        (typeof data.error === 'string' ? data.error : undefined)
      : typeof data === 'string'
        ? data
        : undefined) ||
    e?.message ||
    '';

  const contact = raw.match(/ACTION_REQUIRE_CONTACT:(sms|email):([^:]*):([\s\S]*)/);
  if (contact) {
    return {
      kind: 'require_contact',
      channel: contact[1] as 'sms' | 'email',
      target: contact[2],
      message: (contact[3] || '请输入 6 位验证码').trim(),
    };
  }
  if (raw.includes('ACTION_REQUIRE_BIND')) {
    return {
      kind: 'require_bind',
      message: raw.replace(/^.*ACTION_REQUIRE_BIND:\s*/, '').trim(),
    };
  }
  if (raw.includes('ACTION_REQUIRE_TOTP_SETUP')) {
    return {
      kind: 'require_setup',
      message: raw.replace(/^.*ACTION_REQUIRE_TOTP_SETUP:\s*/, '').trim(),
    };
  }
  if (raw.includes('ACTION_REQUIRE_ADMIN_PASSWORD')) {
    return {
      kind: 'require_admin_password',
      message: raw.replace(/^.*ACTION_REQUIRE_ADMIN_PASSWORD:\s*/, '').trim(),
    };
  }
  if (raw.includes('ACTION_REQUIRE_TOTP')) {
    return {
      kind: 'require_totp',
      message: raw.replace(/^.*ACTION_REQUIRE_TOTP:\s*/, '').trim(),
    };
  }
  return {
    kind: 'other',
    message: raw.trim(),
    isServerError: typeof status === 'number' && status >= 500,
  };
}

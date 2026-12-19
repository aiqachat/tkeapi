/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

/** 配合 skipErrorHandler，只弹一次业务错误 */
export function apiErrMsg(e: unknown, fallback: string): string {
  const err = e as {
    response?: { data?: { error?: { message?: string }; message?: string } };
  };
  return err?.response?.data?.error?.message || err?.response?.data?.message || fallback;
}

export const SKIP_ERR = { skipErrorHandler: true } as const;

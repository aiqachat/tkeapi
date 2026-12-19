/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useCallback } from 'react';
import { App } from 'antd';

const CONFIRM_BODY = (
  <div style={{ lineHeight: 1.6 }}>
    <p>将在后台分批删除本地缓存，并尽力调用上游 DeleteAsset（约 1 秒/条，全局串行防限流）。</p>
    <p>点击一次即可开始；可刷新列表查看本地进度。重复点击若任务未结束会提示「清空进行中」。</p>
    <p style={{ marginBottom: 0 }}><strong>此操作不可撤销，请确认。</strong></p>
  </div>
);

/** App.useApp().modal.confirm，继承 ConfigProvider 主题 */
export function useClearCacheConfirm() {
  const { modal } = App.useApp();
  return useCallback(
    (title: string, onOk: () => void | Promise<void>) =>
      modal.confirm({
        centered: true,
        title,
        content: CONFIRM_BODY,
        okText: '确定清空',
        okType: 'danger',
        cancelText: '取消',
        onOk,
      }),
    [modal],
  );
}

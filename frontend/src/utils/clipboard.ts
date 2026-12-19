import { message } from 'antd';

/**
 * 极简通用的剪贴板复制工具函数
 * 兼容 HTTPS、HTTP、局域网/公网 IP 直接访问以及各种浏览器环境
 */
export async function copyToClipboard(text: string): Promise<boolean> {
  if (!text && text !== '') return false;

  // 1. 优先使用安全上下文下的现代 Clipboard API
  if (typeof navigator !== 'undefined' && navigator.clipboard && window.isSecureContext) {
    try {
      await navigator.clipboard.writeText(text);
      return true;
    } catch {
      // 浏览器权限受限或失败时继续降级
    }
  }

  if (typeof document === 'undefined') return false;

  // 2. 无焦点侵入的 copy 事件拦截（与 Ant Design v6 Typography copyable 同源，兼容 HTTP/IP 且不受 Modal 焦点锁影响）
  let copiedByEvent = false;
  const onCopy = (event: ClipboardEvent) => {
    if (!event.clipboardData) return;
    event.stopPropagation();
    event.preventDefault();
    event.clipboardData.clearData();
    event.clipboardData.setData('text/plain', text);
    copiedByEvent = true;
  };
  try {
    document.addEventListener('copy', onCopy, { capture: true });
    document.execCommand('copy');
    if (copiedByEvent) return true;
  } catch {
    // 继续降级至 textarea 选区方案
  } finally {
    document.removeEventListener('copy', onCopy, { capture: true });
  }

  // 3. IP / 无 SSL HTTP / 选区兜底方案（挂载至当前浮层容器内，避免被 Antd Modal/Drawer 焦点锁抢回焦点）
  let ta: HTMLTextAreaElement | null = null;
  try {
    ta = document.createElement('textarea');
    ta.value = text;
    ta.setAttribute('readonly', '');
    ta.style.position = 'fixed';
    ta.style.top = '0';
    ta.style.left = '0';
    ta.style.width = '1px';
    ta.style.height = '1px';
    ta.style.padding = '0';
    ta.style.border = 'none';
    ta.style.outline = 'none';
    ta.style.boxShadow = 'none';
    ta.style.background = 'transparent';
    ta.style.opacity = '0';
    const host =
      (document.activeElement instanceof HTMLElement &&
        document.activeElement.closest('.ant-modal-content, .ant-drawer-content')) ||
      document.body;
    host.appendChild(ta);
    ta.focus({ preventScroll: true });
    ta.select();
    ta.setSelectionRange(0, text.length);
    return document.execCommand('copy');
  } catch (err) {
    console.warn('copyToClipboard failed:', err);
    return false;
  } finally {
    if (ta && ta.parentNode) {
      ta.parentNode.removeChild(ta);
    }
  }
}

/**
 * 便捷复制并触发 Ant Design 提示消息
 */
export async function copyWithFeedback(
  text: string,
  successMsg: string = '已复制到剪贴板',
  errorMsg: string = '复制失败'
): Promise<boolean> {
  const ok = await copyToClipboard(text);
  if (ok) {
    if (successMsg) message.success(successMsg);
  } else {
    if (errorMsg) message.error(errorMsg);
  }
  return ok;
}

/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

const meta = {
  name: 'high_availability_channel',
  title: '高可用渠道',
  tabs: [
    {
      key: 'ha_config',
      label: '高可用参数配置',
      component: () => import('./HaConfigPanel'),
    },
    {
      key: 'ha_logs',
      label: '使用日志记录',
      component: () => import('./HaLogs'),
    },
  ],
};

export default meta;

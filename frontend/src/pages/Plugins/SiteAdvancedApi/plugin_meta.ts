/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

const meta = {
  name: 'site_advanced_api',
  title: '站点高级API接口',
  tabs: [
    {
      key: 'api_endpoints',
      label: '接口列表',
      component: () => import('./SiteAdvancedApiEndpointsTab'),
    },
    {
      key: 'api_security',
      label: '接口调用安全',
      component: () => import('./SiteAdvancedApiSecurityTab'),
    },
  ],
};

export default meta;

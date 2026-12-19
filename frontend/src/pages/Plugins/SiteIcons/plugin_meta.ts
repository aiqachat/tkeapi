/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

const meta = {
  name: 'site_icons',
  title: '图标库管理',
  tabs: [
    {
      key: 'icon_library',
      label: '图标库管理',
      component: () => import('./SiteIconsManager'),
    },
  ],
};

export default meta;

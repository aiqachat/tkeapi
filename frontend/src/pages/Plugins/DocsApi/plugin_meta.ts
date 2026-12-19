/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

const meta = {
  name: 'docs_api',
  title: 'API 文档管理',
  tabs: [
    {
      key: 'docs_manager',
      label: '文档管理',
      component: () => import('./DocsManager'),
    },
  ],
};

export default meta;

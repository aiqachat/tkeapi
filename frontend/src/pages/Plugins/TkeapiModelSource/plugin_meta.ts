/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

const meta = {
  name: 'tkeapi_model_source',
  title: 'TKEAPI模型源运营',
  tabs: [
    {
      key: 'sources',
      label: '模型源管理',
      component: () => import('./TkeapiModelSourcePanel'),
    },
  ],
};

export default meta;

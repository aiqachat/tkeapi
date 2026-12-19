/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia 
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { lazy } from 'react';

// 仅精确按需扫描插件入口文件，禁止递归 /**/*.tsx 导致 600+ 内部细碎组件被碎片化拆包
const pluginComponents = import.meta.glob([
  './pages/Plugins/*.tsx',
  './pages/Plugins/*/*.tsx',
  './pages/Plugins/*/components/*.tsx',
  './pages/Plugins/ApiHosting/user/HostingConsolePage.tsx',
]);

const missingModule = () =>
  React.createElement(
    'div',
    { style: { padding: '20px', textAlign: 'center', color: '#666' } },
    'Plugin module is not installed or has been removed.'
  );

const loadPluginComponent = (path: string) => {
  const importFn = pluginComponents[`./pages/Plugins/${path}`];
  if (importFn) {
    return lazy(importFn as any);
  }
  return missingModule;
};

const silentMissingModule = () => null;

const loadOptionalPluginComponent = (path: string) => {
  const importFn = pluginComponents[`./pages/Plugins/${path}`];
  if (importFn) {
    return lazy(async () => {
      try {
        return (await (importFn as any)()) as { default: React.ComponentType<any> };
      } catch (err) {
        console.warn(`[plugins-registry] Failed to load optional plugin component (${path}):`, err);
        return { default: silentMissingModule };
      }
    });
  }
  return silentMissingModule;
};

export const RelayAPI = loadPluginComponent('DocsApi/RelayAPI.tsx');
export const PluginsList = loadPluginComponent('PluginsList.tsx');
export const PluginConfig = loadPluginComponent('PluginConfig.tsx');
export const ArkUserDashboard = loadPluginComponent('VolcengineArkMonitor/ArkUserDashboard.tsx');
export const MerchantCenter = loadPluginComponent('MerchantCenter/MerchantCenter.tsx');
export const MerchantCollections = loadPluginComponent('MerchantPay/Collections.tsx');
export const hasMerchantPayPlugin = Boolean(pluginComponents['./pages/Plugins/MerchantPay/Ledger.tsx']);
export const MerchantPayLedger = loadOptionalPluginComponent('MerchantPay/Ledger.tsx');

export const HostingConsolePage = loadPluginComponent('ApiHosting/user/HostingConsolePage.tsx');

// PluginConfig internal dependencies
export const MerchantSettingsPanel = loadPluginComponent('MerchantCenter/SettingsPanel.tsx');
export const AdminPresetAssets = loadPluginComponent('AssetManager/AdminPresetAssets.tsx');
export const RelayConvertAssets = loadPluginComponent('AssetManager/RelayConvertAssets.tsx');
export const ApiProxyAssets = loadPluginComponent('AssetManager/ApiProxyAssets.tsx');
export const CloudAssetsTab = loadPluginComponent('AssetManager/CloudAssetsTab.tsx');
export const ApiAccessConfig = loadPluginComponent('AssetManager/ApiAccessConfig.tsx');
export const AssetModerationTab = loadPluginComponent('AssetManager/AssetModerationTab.tsx');
export const AssetAuditLogsTab = loadPluginComponent('AssetManager/AssetAuditLogsTab.tsx');
export const AssetApiLogsTab = loadPluginComponent('AssetManager/AssetApiLogsTab.tsx');

export const ThemePromoLanding = loadPluginComponent('TeamMarketing/ThemePromoLanding.tsx');
export const PortalManager = loadPluginComponent('SitePortal/PortalManager.tsx');
export const PortalStyleSelection = loadPluginComponent('SitePortal/PortalStyleSelection.tsx');
export const PortalManagerPro = loadPluginComponent('SitePortalPro/PortalManager.tsx');
export const PortalArticleManagerPro = loadPluginComponent('SitePortalPro/PortalArticleManagerPro.tsx');
export const PortalStyleSelectionPro = loadPluginComponent('SitePortalPro/PortalStyleSelection.tsx');
export const PortalDocsViewer = loadPluginComponent('SitePortalPro/PortalDocsViewer.tsx');
export const PortalBlogViewer = loadPluginComponent('SitePortalPro/PortalBlogViewer.tsx');
export const PortalDocsManager = loadPluginComponent('SitePortalPro/PortalDocsManager.tsx');

// User-facing plugin pages (all under pages/Plugins/)
export const Playground = loadPluginComponent('Playground/Playground.tsx');
export const PlaygroundHome = loadPluginComponent('Playground/PlaygroundHome.tsx');
export const Playground2026 = loadPluginComponent('Playground_2026/Playground.tsx');
export const PlaygroundHome2026 = loadPluginComponent('Playground_2026/PlaygroundHome.tsx');
export const WorkflowCreateBootstrap2026 = loadPluginComponent(
  'Playground_2026/components/WorkflowCreateBootstrap.tsx',
);
export const ModelMarketplace = loadPluginComponent('ModelMarketplace/ModelMarketplace.tsx');
export const UserAssets = loadPluginComponent('UserAssets/UserAssets.tsx');
export const FileLibraryPage = loadPluginComponent('FileLibrary/FileLibraryPage.tsx');
export const AdvancedMarketing = loadPluginComponent('AdvancedMarketing/AdvancedMarketing.tsx');
export const ReferralModelUsage = loadPluginComponent('AdvancedMarketing/ReferralModelUsage.tsx');
export const ReferralModelUsagePage = loadPluginComponent('AdvancedMarketing/ReferralModelUsagePage.tsx');
export const PlaygroundChatConfigTab = loadPluginComponent(
  'Playground_2026/components/PlaygroundChatConfigTab.tsx',
);
export const PlaygroundThemeStyleConfigTab = loadPluginComponent(
  'Playground_2026/components/PlaygroundThemeStyleConfigTab.tsx',
);
export const PlaygroundDemoImageConfig = loadPluginComponent(
  'Playground_2026/components/PlaygroundDemoImageConfig.tsx',
);
export const PlaygroundUserNavConfig = loadPluginComponent(
  'Playground_2026/components/PlaygroundUserNavConfig.tsx',
);
export const PlaygroundImageEditConfigTab = loadPluginComponent(
  'Playground_2026/components/PlaygroundImageEditConfigTab.tsx',
);
export const PlaygroundWorkflowConfigTab = loadPluginComponent(
  'Playground_2026/components/PlaygroundWorkflowConfigTab.tsx',
);
export const Playground2026ModelsTab = loadPluginComponent(
  'Playground_2026/components/PlaygroundModelsTab.tsx',
);
export const Playground2026SchemesTab = loadPluginComponent(
  'Playground_2026/components/PlaygroundSchemesTab.tsx',
);
export const MarketingGamePopupHost = loadOptionalPluginComponent(
  'MarketingGames/MarketingGamePopupHost.tsx',
);
export const MarketingGameCampaignEdit = loadPluginComponent(
  'MarketingGames/CampaignEdit.tsx',
);
export const PlanEdit = loadPluginComponent('MarketingMembership/PlanEdit.tsx');
export const MarketingMembershipCampaignEdit = loadPluginComponent(
  'MarketingMembership/CampaignEdit.tsx',
);
export const MyTickets = loadPluginComponent('SupportTickets/MyTickets.tsx');
export const KlingExtensionCallLogsPanel = loadOptionalPluginComponent(
  'KlingExtensionApis/CallLogsPanel.tsx',
);

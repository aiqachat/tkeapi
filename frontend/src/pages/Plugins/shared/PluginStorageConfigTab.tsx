/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React from 'react';
import { Typography, Tag, Alert, type FormInstance } from 'antd';
import { CloudServerOutlined, CheckCircleOutlined, InfoCircleOutlined } from '@ant-design/icons';
import { Link } from 'react-router-dom';
import { STORAGE_PROVIDERS, StorageConfigPanel, getStorageProvider } from '../../../components/Storage';

const { Text } = Typography;

export const INDEPENDENT_STORAGE_PLUGINS = new Set([
  'upstream_asset_relay',
  'asset_manager',
  'asset_manager_intl',
  'file_library',
  'playground',
  'playground_2026',
  'merchant_center',
  'model_market_home',
]);

export interface PluginStorageHint {
  storageTabKey?: string;
  usage: string;
}

const ASSET_MANAGER_USAGE = 'Base64 转素材 ID（asset://）、预设及用户素材/人像上传依赖存储桶';

export const PLUGIN_STORAGE_HINTS: Record<string, PluginStorageHint> = {
  upstream_asset_relay: {
    storageTabKey: 'storage',
    usage: 'Base64 媒体转素材 ID（asset://）需存储桶生成临时链接',
  },
  asset_manager: { storageTabKey: 'storage', usage: ASSET_MANAGER_USAGE },
  asset_manager_intl: { storageTabKey: 'storage', usage: ASSET_MANAGER_USAGE },
  file_library: { storageTabKey: 'storage', usage: '文件上传、直传与外链分发依赖存储桶' },
  playground_2026: { storageTabKey: 'pg_storage', usage: '作品持久化、项目资产与参考图上传依赖存储桶' },
  playground: { storageTabKey: 'pg_storage', usage: '作品持久化与参考图上传依赖存储桶' },
  site_portal_pro: { storageTabKey: 'storage', usage: '门户/文章/文档本地图片上传依赖站点存储桶（外链不受影响）' },
  site_portal: { storageTabKey: 'storage', usage: '门户本地图片上传依赖站点存储桶（外链不受影响）' },
  docs_api: { usage: '文档本地插图上传依赖站点存储桶（外链不受影响）' },
  site_icons: { usage: '上传自定义图标依赖站点存储桶（内置图标不受影响）' },
};

export interface PluginStorageConfigTabProps {
  name: string;
  adminPath: string;
  storageForm: FormInstance;
  storageConfig: any;
  savingStorage: boolean;
  onSaveStorage: () => Promise<void>;
  isLight: boolean;
  isPlaygroundLike: boolean;
}

export const PluginStorageConfigTab: React.FC<PluginStorageConfigTabProps> = ({
  name,
  adminPath,
  storageForm,
  storageConfig,
  savingStorage,
  onSaveStorage,
  isLight,
  isPlaygroundLike,
}) => {
  const hasIndependentStorage = !!name && INDEPENDENT_STORAGE_PLUGINS.has(name);
  const globalStorage = storageConfig?.global_storage;
  const globalProfileName = storageConfig?.global_profile_name || globalStorage?.name || '';
  const globalProvider = storageConfig?.global_provider || globalStorage?.provider || 'tos';
  const globalBucket = storageConfig?.global_bucket || globalStorage?.bucket || '';
  const globalEndpoint = storageConfig?.global_endpoint || globalStorage?.endpoint || '';
  const globalRegion = storageConfig?.global_region || globalStorage?.region;
  const globalPathPrefix = storageConfig?.global_path_prefix || globalStorage?.path_prefix;

  return (
    <div>
      {name === 'file_library' && (
        <Alert
          type="info"
          showIcon
          style={{ marginBottom: 16 }}
          message="素材库存储与直传建议"
          description="建议使用独立 TOS / COS 私有读写桶（外链到期失效、删除即吊销），并按下方指引配置 CORS PUT 开启客户端直传，节省服务器带宽。"
        />
      )}
      {hasIndependentStorage ? (
        <StorageConfigPanel
          form={storageForm}
          namePrefix={[]}
          standalone={true}
          pluginName={name}
          onSaveStandalone={onSaveStorage}
          savingStandalone={savingStorage}
          maskedSecrets={Object.fromEntries(
            STORAGE_PROVIDERS.map((p) => [
              p.fieldKeys.keySecret,
              storageConfig?.[`${p.fieldKeys.keySecret}_masked`] || '',
            ]),
          )}
          globalSnapshot={
            storageConfig?.global_configured
              ? {
                  profileName: globalProfileName || undefined,
                  provider: globalProvider,
                  bucket: globalBucket,
                  endpoint: globalEndpoint,
                  region: globalRegion,
                  pathPrefix: globalPathPrefix,
                }
              : undefined
          }
          siteSettingsHref={`/${adminPath}/settings?tab=database&subtab=storage`}
          extraBottomContent={
            isPlaygroundLike || name === 'file_library' ? (
              <div
                style={{
                  marginTop: 16,
                  padding: '16px 20px',
                  borderRadius: 8,
                  background: isLight ? 'rgba(22,119,255,0.03)' : 'rgba(22,119,255,0.06)',
                  border: isLight ? '1px solid rgba(22,119,255,0.15)' : '1px solid rgba(22,119,255,0.2)',
                }}
              >
                <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginBottom: 10 }}>
                  <InfoCircleOutlined style={{ color: '#1677ff', fontSize: 14 }} />
                  <Text strong style={{ color: isLight ? '#1f2937' : '#fff', fontSize: 13 }}>
                    前端直传 CORS 配置
                  </Text>
                  <Tag color="blue" style={{ margin: 0, fontSize: 11 }}>
                    推荐
                  </Tag>
                </div>
                <Text
                  style={{
                    color: isLight ? 'rgba(0,0,0,0.55)' : 'rgba(255,255,255,0.55)',
                    fontSize: 12,
                    lineHeight: '20px',
                    display: 'block',
                    marginBottom: 10,
                  }}
                >
                  开启后，素材库、创作中心等前端上传将直连对象存储（TOS / COS 等），无需服务器中转，大幅节省带宽。直传走存储桶官方域名，访问仍支持自定义域名；未配置时自动降级为服务器中转。
                </Text>
                <div
                  style={{
                    background: isLight ? '#f8fafc' : '#1a1a2e',
                    borderRadius: 6,
                    padding: '10px 14px',
                    fontSize: 12,
                  }}
                >
                  <div style={{ marginBottom: 6 }}>
                    <Text style={{ color: '#1677ff', fontSize: 12 }}>操作路径：</Text>
                    <Text style={{ color: isLight ? 'rgba(0,0,0,0.65)' : 'rgba(255,255,255,0.65)', fontSize: 12 }}>
                      对象存储控制台（TOS / COS 等）→ 目标 Bucket → 安全 / 权限管理 → CORS 跨域设置 → 添加规则
                    </Text>
                  </div>
                  {[
                    {
                      label: '允许来源 AllowedOrigin',
                      value: '本站完整域名，如 https://your-domain.com（本地可填 http://localhost:5173，生产勿填 *）',
                    },
                    { label: '允许方法 AllowedMethod', value: 'PUT、GET、HEAD' },
                    { label: '允许请求头 AllowedHeader', value: '*（或 Content-Type、Content-Length）' },
                    { label: '暴露响应头 ExposeHeader', value: 'ETag' },
                    { label: '预检缓存 MaxAgeSeconds', value: '3600' },
                  ].map((item) => (
                    <div key={item.label} style={{ display: 'flex', gap: 8, marginBottom: 3, alignItems: 'flex-start' }}>
                      <Text style={{ color: isLight ? 'rgba(0,0,0,0.45)' : 'rgba(255,255,255,0.4)', fontSize: 11, whiteSpace: 'nowrap', minWidth: 160 }}>
                        {item.label}:
                      </Text>
                      <Text style={{ color: isLight ? '#1f2937' : '#e2e8f0', fontSize: 11 }}>{item.value}</Text>
                    </div>
                  ))}
                </div>
                <Text style={{ color: isLight ? 'rgba(0,0,0,0.35)' : 'rgba(255,255,255,0.3)', fontSize: 11, marginTop: 8, display: 'block' }}>
                  💡 保存即生效，无需重启服务；未配置时自动降级为服务器中转，不影响正常使用。
                </Text>
              </div>
            ) : null
          }
        />
      ) : (
        <div
          style={{
            background: isLight ? '#fff' : '#141414',
            borderRadius: 8,
            border: isLight ? '1px solid rgba(0,0,0,0.08)' : '1px solid rgba(255,255,255,0.08)',
            padding: '20px',
          }}
        >
          <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginBottom: 16 }}>
            <CloudServerOutlined style={{ color: '#1677ff', fontSize: 16 }} />
            <Text strong style={{ color: isLight ? '#1f2937' : '#fff', fontSize: 14 }}>
              对象存储配置
            </Text>
          </div>

          <Alert
            type={storageConfig?.global_configured ? 'success' : 'warning'}
            showIcon
            icon={storageConfig?.global_configured ? <CheckCircleOutlined /> : <InfoCircleOutlined />}
            message={storageConfig?.global_configured ? '已使用全局存储设置' : '未配置存储'}
            description={
              <div>
                <p style={{ margin: 0 }}>
                  当前存储默认使用管理后台「<Link to={`/${adminPath}/settings?tab=database&subtab=storage`}>站点设置 → 存储设置</Link>」里面的对象存储配置，无需在此处单独进行配置。站点默认厂商变更后，本页会同步显示。
                </p>
                {storageConfig?.global_configured ? (
                  <div style={{ marginTop: 12, borderTop: isLight ? '1px solid rgba(0,0,0,0.06)' : '1px solid rgba(255,255,255,0.08)', paddingTop: 8 }}>
                    <p style={{ margin: '4px 0 0 0', fontSize: 12 }}>
                      <b>已启用全局存储设置：</b>
                    </p>
                    {globalProfileName ? (
                      <p style={{ margin: '4px 0 0 0', fontSize: 12 }}>
                        当前默认配置: <code style={{ background: isLight ? '#f3f4f6' : '#27272a', padding: '2px 4px', borderRadius: 4, fontFamily: 'monospace' }}>{globalProfileName}</code>
                      </p>
                    ) : null}
                    <p style={{ margin: '4px 0 0 0', fontSize: 12 }}>
                      全局提供商: <code style={{ background: isLight ? '#f3f4f6' : '#27272a', padding: '2px 4px', borderRadius: 4, fontFamily: 'monospace' }}>{getStorageProvider(globalProvider).name}</code>
                    </p>
                    <p style={{ margin: '4px 0 0 0', fontSize: 12 }}>
                      全局 Bucket: <code style={{ background: isLight ? '#f3f4f6' : '#27272a', padding: '2px 4px', borderRadius: 4, fontFamily: 'monospace' }}>{globalBucket || '—'}</code>
                    </p>
                    {globalEndpoint ? (
                      <p style={{ margin: '4px 0 0 0', fontSize: 12 }}>
                        Endpoint: <code style={{ background: isLight ? '#f3f4f6' : '#27272a', padding: '2px 4px', borderRadius: 4, fontFamily: 'monospace' }}>{globalEndpoint}</code>
                      </p>
                    ) : null}
                  </div>
                ) : (
                  <div style={{ marginTop: 12, color: '#ff4d4f' }}>
                    <p style={{ margin: 0, fontSize: 12 }}>
                      ⚠️ 系统提示：管理后台尚未配置全局对象存储，请先前往「<Link to={`/${adminPath}/settings?tab=database&subtab=storage`}>站点设置 → 存储设置</Link>」中完成对象存储配置。
                    </p>
                  </div>
                )}
              </div>
            }
            style={{
              background: storageConfig?.global_configured ? 'rgba(82,196,26,0.06)' : 'rgba(250,173,20,0.06)',
              border: storageConfig?.global_configured ? '1px solid rgba(82,196,26,0.2)' : '1px solid rgba(250,173,20,0.2)',
              padding: '16px',
            }}
          />
        </div>
      )}
    </div>
  );
};

export default PluginStorageConfigTab;

/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useEffect, useState } from 'react';
import {
  Alert,
  Button,
  Checkbox,
  Descriptions,
  Drawer,
  Empty,
  InputNumber,
  Modal,
  Radio,
  Select,
  Space,
  Spin,
  Switch,
  Tabs,
  Tag,
  Typography,
  message,
} from 'antd';
import {
  CheckCircleOutlined,
  CloudSyncOutlined,
  ExclamationCircleOutlined,
  HistoryOutlined,
  SettingOutlined,
  SyncOutlined,
  WarningOutlined,
} from '@ant-design/icons';
import { adminRequest as request } from '../../../utils/request';
import { formatApiDateTime } from '../../../utils/timedisplay';
import {
  MIRROR_SYNC_INTERVAL_OPTIONS,
  formatMirrorAction,
  formatMirrorPhase,
  type MirrorJobView,
  type MirrorPreviewResponse,
  type MirrorStatusResponse,
  type TkeapiModelSource,
} from './shared';

const { Text } = Typography;

interface DisableMirrorModalProps {
  open: boolean;
  source: TkeapiModelSource | null;
  onCancel: () => void;
  onCompleted: (job: MirrorJobView | null, updatedSource?: TkeapiModelSource) => void;
}

export const DisableMirrorModal: React.FC<DisableMirrorModalProps> = ({
  open,
  source,
  onCancel,
  onCompleted,
}) => {
  const [loading, setLoading] = useState(false);
  const [preview, setPreview] = useState<MirrorPreviewResponse | null>(null);
  const [mode, setMode] = useState<'keep' | 'restore'>('keep');
  const [unlistMirrorModels, setUnlistMirrorModels] = useState(true);
  const [submitting, setSubmitting] = useState(false);

  useEffect(() => {
    if (!open || !source) return;
    setMode('keep');
    setUnlistMirrorModels(true);
    let active = true;
    setLoading(true);
    void (async () => {
      try {
        const res = (await request.get(
          `/plugins/tkeapi_model_source/sources/${source.id}/mirror/preview`,
        )) as MirrorPreviewResponse;
        if (active) {
          setPreview(res);
        }
      } catch {
        // request.ts 统一提示
      } finally {
        if (active) setLoading(false);
      }
    })();
    return () => {
      active = false;
    };
  }, [open, source]);

  const hasBackup = Boolean(preview?.has_backup_snapshot);

  const handleConfirm = async () => {
    if (!source) return;
    setSubmitting(true);
    try {
      const res = (await request.post(
        `/plugins/tkeapi_model_source/sources/${source.id}/mirror/disable`,
        {
          restore_backup: mode === 'restore' && hasBackup,
          unlist_mirror_models: unlistMirrorModels,
        },
      )) as { job?: MirrorJobView | null; source?: TkeapiModelSource; restoring?: boolean };
      if (res.restoring && res.job) {
        message.success('已关闭源站镜像，后台正在分批还原开启镜像前的站点状态');
        onCompleted(res.job, res.source);
      } else {
        message.success('已关闭源站镜像并转为普通选品模式，其他模型源已解除锁定');
        onCompleted(null, res.source);
      }
    } catch {
      // request.ts 统一提示
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <Modal
      open={open}
      title={`关闭源站镜像 · ${source?.name || ''}`}
      width={520}
      destroyOnHidden
      onCancel={onCancel}
      okText="确认关闭源站镜像"
      okButtonProps={{ danger: true, loading: submitting, disabled: loading }}
      onOk={() => void handleConfirm()}
    >
      {loading ? (
        <div style={{ padding: '24px 0', textAlign: 'center' }}>
          <Spin />
        </div>
      ) : (
        <Space vertical size={12} style={{ width: '100%' }}>
          <Radio.Group value={mode} onChange={(e) => setMode(e.target.value)} style={{ width: '100%' }}>
            <Space vertical size={10} style={{ width: '100%' }}>
              <Radio value="keep">
                <Text strong>保留当前模型现状，转为普通选品模式</Text>
                <div>
                  <Text type="secondary" style={{ fontSize: 12 }}>
                    已同步的镜像模型留在架上转为手动管理；其他模型源解除锁定（保持停用，按需手动启用）。
                  </Text>
                </div>
              </Radio>
              <Radio value="restore" disabled={!hasBackup}>
                <Text strong>还原开启镜像前的原站点状态（后台异步分批执行）</Text>
                <div>
                  <Text type="secondary" style={{ fontSize: 12 }}>
                    {hasBackup && preview
                      ? `可恢复原本地模型 ${preview.backup_summary.unlisted_local_models} 个、原其他模型源 ${preview.backup_summary.disabled_other_sources} 个、原手动渠道 ${preview.backup_summary.disabled_manual_channels} 个。`
                      : '开启镜像前站点无被清场的旧模型/源/渠道快照，无需还原。'}
                  </Text>
                </div>
              </Radio>
            </Space>
          </Radio.Group>

          {mode === 'restore' && hasBackup ? (
            <div style={{ marginLeft: 24 }}>
              <Checkbox
                checked={unlistMirrorModels}
                onChange={(e) => setUnlistMirrorModels(e.target.checked)}
              >
                <Text style={{ fontSize: 12.5 }}>同时下架本次源站镜像同步的模型（推荐）</Text>
              </Checkbox>
            </div>
          ) : null}
        </Space>
      )}
    </Modal>
  );
};

interface MirrorManageDrawerProps {
  open: boolean;
  source: TkeapiModelSource | null;
  onClose: () => void;
  onJobStarted: (job: MirrorJobView, updatedSource?: TkeapiModelSource) => void;
  onOpenDisable: () => void;
}

export const MirrorManageDrawer: React.FC<MirrorManageDrawerProps> = ({
  open,
  source,
  onClose,
  onJobStarted,
  onOpenDisable,
}) => {
  const [loading, setLoading] = useState(false);
  const [statusData, setStatusData] = useState<MirrorStatusResponse | null>(null);
  const [pricingMode, setPricingMode] = useState<'sync' | 'add' | 'mul'>('sync');
  const [markupValue, setMarkupValue] = useState<number>(0.1);
  const [syncMetadata, setSyncMetadata] = useState<boolean>(true);
  const [intervalMinutes, setIntervalMinutes] = useState<number>(30);
  const [saving, setSaving] = useState(false);
  const [triggering, setTriggering] = useState(false);

  const loadStatus = async (sourceId: number) => {
    setLoading(true);
    try {
      const res = (await request.get(
        `/plugins/tkeapi_model_source/sources/${sourceId}/mirror/status`,
      )) as MirrorStatusResponse;
      setStatusData(res);
      setPricingMode(
        res.mirror_pricing_mode === 'add' || res.mirror_pricing_mode === 'mul'
          ? res.mirror_pricing_mode
          : 'sync',
      );
      setMarkupValue(
        res.mirror_pricing_mode === 'mul'
          ? res.mirror_markup_value || 1.15
          : res.mirror_pricing_mode === 'add'
            ? res.mirror_markup_value || 0.1
            : 0.1,
      );
      setSyncMetadata(res.mirror_sync_metadata !== 0);
      setIntervalMinutes(res.auto_sync_interval_minutes >= 5 ? res.auto_sync_interval_minutes : 30);
    } catch {
      // request.ts 统一提示
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    if (open && source) {
      void loadStatus(source.id);
    }
  }, [open, source?.id]);

  const handleSaveConfig = async () => {
    if (!source) return;
    setSaving(true);
    try {
      const res = (await request.put(
        `/plugins/tkeapi_model_source/sources/${source.id}/mirror/config`,
        {
          pricing_mode: pricingMode,
          markup_value: pricingMode === 'sync' ? 0 : markupValue,
          sync_metadata: syncMetadata,
          auto_sync_interval_minutes: intervalMinutes,
          trigger_sync: true,
        },
      )) as { job?: MirrorJobView; source?: TkeapiModelSource };
      message.success('镜像配置已保存，已触发异步同步');
      if (res.job) {
        onJobStarted(res.job, res.source);
      }
      void loadStatus(source.id);
    } catch {
      // request.ts 统一提示
    } finally {
      setSaving(false);
    }
  };

  const handleTriggerSync = async (forceAllowEmpty: boolean) => {
    if (!source) return;
    setTriggering(true);
    try {
      const res = (await request.post(
        `/plugins/tkeapi_model_source/sources/${source.id}/mirror/sync`,
        { force_allow_empty: forceAllowEmpty },
      )) as { job?: MirrorJobView; already_running?: boolean };
      if (res.already_running) {
        message.info('当前已有镜像同步任务正在运行');
      } else {
        message.success(
          forceAllowEmpty ? '已启动强制覆盖同步任务' : '已启动异步源站镜像同步任务',
        );
      }
      if (res.job) {
        onJobStarted(res.job);
      }
      void loadStatus(source.id);
    } catch {
      // request.ts 统一提示
    } finally {
      setTriggering(false);
    }
  };

  const renderJobStatusTag = (job: MirrorJobView) => {
    if (job.status === 'running' || job.status === 'queued') {
      return (
        <Tag color="processing" icon={<SyncOutlined spin />} style={{ margin: 0 }}>
          {formatMirrorPhase(job.phase)}
        </Tag>
      );
    }
    if (job.guard_triggered === 1) {
      return (
        <Tag color="warning" icon={<WarningOutlined />} style={{ margin: 0 }}>
          防误杀熔断
        </Tag>
      );
    }
    if (job.status === 'completed') {
      return (
        <Tag color="success" icon={<CheckCircleOutlined />} style={{ margin: 0 }}>
          已完成
        </Tag>
      );
    }
    return (
      <Tag color="error" icon={<ExclamationCircleOutlined />} style={{ margin: 0 }}>
        失败
      </Tag>
    );
  };

  return (
    <Drawer
      open={open}
      onClose={onClose}
      title={
        <Space size={8}>
          <CloudSyncOutlined />
          <span>源站镜像管理 · {source?.name || ''}</span>
        </Space>
      }
      size="large"
      styles={{ body: { paddingTop: 12 } }}
      extra={
        source?.mirror_enabled === 1 ? (
          <Space size={6}>
            <Button
              size="small"
              type="primary"
              icon={<SyncOutlined spin={triggering} />}
              loading={triggering}
              onClick={() => void handleTriggerSync(false)}
            >
              立即异步同步
            </Button>
            <Button size="small" danger onClick={onOpenDisable}>
              关闭源站镜像
            </Button>
          </Space>
        ) : null
      }
    >
      {loading && !statusData ? (
        <div style={{ padding: '40px 0', textAlign: 'center' }}>
          <Spin />
        </div>
      ) : (
        <Tabs
          defaultActiveKey="history"
          items={[
            {
              key: 'history',
              label: (
                <Space size={5}>
                  <HistoryOutlined />
                  <span>同步记录 ({statusData?.recent_jobs?.length ?? 0})</span>
                </Space>
              ),
              children: (
                <Space vertical size={10} style={{ width: '100%' }}>
                  {statusData?.recent_jobs?.[0]?.guard_triggered === 1 ? (
                    <Alert
                      type="warning"
                      showIcon
                      title="最近一次同步触发了防误杀空列表/骤降保护"
                      description={
                        <Space vertical size={6} style={{ width: '100%' }}>
                          <span>{statusData.recent_jobs[0].warnings?.[0]}</span>
                          <Button
                            size="small"
                            danger
                            loading={triggering}
                            onClick={() => void handleTriggerSync(true)}
                          >
                            确认源站确实下架，立即强制覆盖同步
                          </Button>
                        </Space>
                      }
                    />
                  ) : null}

                  {!statusData?.recent_jobs?.length ? (
                    <Empty description="暂无镜像同步记录" />
                  ) : (
                    statusData.recent_jobs.map((job) => (
                      <div
                        key={job.id}
                        style={{
                          padding: '10px 12px',
                          borderRadius: 8,
                          border:
                            '1px solid var(--ant-color-border-secondary, rgba(128,128,128,0.2))',
                        }}
                      >
                        <div
                          style={{
                            display: 'flex',
                            alignItems: 'center',
                            justifyContent: 'space-between',
                            gap: 8,
                            flexWrap: 'wrap',
                            marginBottom: 6,
                          }}
                        >
                          <Space size={6} wrap>
                            <Text strong style={{ fontSize: 13 }}>
                              #{job.id} {formatMirrorAction(job.action)}
                            </Text>
                            <Tag style={{ margin: 0 }}>
                              {job.trigger_type === 'patrol' ? '定时巡检' : '手动触发'}
                            </Tag>
                            {renderJobStatusTag(job)}
                          </Space>
                          <Text type="secondary" style={{ fontSize: 11.5 }}>
                            {formatApiDateTime(job.created_at)}
                          </Text>
                        </div>

                        <Descriptions
                          size="small"
                          column={3}
                          items={[
                            { key: 'created', label: '新增上架', children: job.created_count },
                            { key: 'relisted', label: '原位复架', children: job.relisted_count },
                            { key: 'updated', label: '更新对齐', children: job.updated_count },
                            { key: 'delisted', label: '同步下架', children: job.delisted_count },
                            { key: 'excluded', label: '已屏蔽跳过', children: job.excluded_count },
                            { key: 'skipped', label: '异常跳过', children: job.skipped_count },
                          ]}
                        />

                        {job.cleared_local_models > 0 ||
                        job.disabled_other_sources > 0 ||
                        job.disabled_manual_channels > 0 ? (
                          <div style={{ marginTop: 4 }}>
                            <Text type="secondary" style={{ fontSize: 12 }}>
                              清场统计：下架原本地模型 {job.cleared_local_models} 个 · 停用其他源{' '}
                              {job.disabled_other_sources} 个 · 暂停手动渠道{' '}
                              {job.disabled_manual_channels} 个
                            </Text>
                          </div>
                        ) : null}

                        {job.error_message ? (
                          <Alert
                            type="error"
                            showIcon
                            style={{ marginTop: 6 }}
                            title={job.error_message}
                          />
                        ) : null}

                        {job.warnings?.length > 0 ? (
                          <div style={{ marginTop: 6 }}>
                            {job.warnings.slice(0, 5).map((w, idx) => (
                              <div key={idx} style={{ fontSize: 12, color: '#d97706' }}>
                                · {w}
                              </div>
                            ))}
                            {job.warnings.length > 5 ? (
                              <Text type="secondary" style={{ fontSize: 11.5 }}>
                                其余 {job.warnings.length - 5} 条告警已折叠
                              </Text>
                            ) : null}
                          </div>
                        ) : null}
                      </div>
                    ))
                  )}
                </Space>
              ),
            },
            {
              key: 'settings',
              label: (
                <Space size={5}>
                  <SettingOutlined />
                  <span>镜像策略设置</span>
                </Space>
              ),
              children: (
                <Space vertical size={14} style={{ width: '100%' }}>
                  <div>
                    <Text strong style={{ display: 'block', marginBottom: 6 }}>
                      镜像定价模式
                    </Text>
                    <Radio.Group
                      value={pricingMode}
                      onChange={(e) => {
                        const next = e.target.value as 'sync' | 'add' | 'mul';
                        setPricingMode(next);
                        if (next === 'mul' && markupValue < 1) setMarkupValue(1.15);
                        if (next === 'add' && markupValue >= 1) setMarkupValue(0.1);
                      }}
                    >
                      <Space vertical size={6}>
                        <Radio value="sync">价格同步（公开价对齐源站、底价对齐拿货价）</Radio>
                        <Radio value="add">拿货成本统一加点（+）</Radio>
                        <Radio value="mul">拿货成本统一乘系数（×）</Radio>
                      </Space>
                    </Radio.Group>
                    {pricingMode !== 'sync' ? (
                      <div style={{ marginTop: 8, display: 'flex', alignItems: 'center', gap: 8 }}>
                        <Text>{pricingMode === 'add' ? '加点数值（+）' : '加价系数（×）'}：</Text>
                        <InputNumber
                          min={pricingMode === 'mul' ? 1 : 0}
                          max={100}
                          step={0.05}
                          precision={4}
                          value={markupValue}
                          onChange={(v) =>
                            setMarkupValue(typeof v === 'number' ? v : pricingMode === 'mul' ? 1 : 0)
                          }
                          style={{ width: 130 }}
                        />
                      </div>
                    ) : null}
                  </div>

                  <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
                    <div>
                      <Text strong>自动镜像同步频率</Text>
                      <div>
                        <Text type="secondary" style={{ fontSize: 12 }}>
                          后台按周期分批增量对齐源站上架/下架与价格变动
                        </Text>
                      </div>
                    </div>
                    <Select
                      value={intervalMinutes}
                      onChange={setIntervalMinutes}
                      options={MIRROR_SYNC_INTERVAL_OPTIONS}
                      style={{ width: 180 }}
                    />
                  </div>

                  <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
                    <div>
                      <Text strong>同步名称、分类、Logo 与排序</Text>
                      <div>
                        <Text type="secondary" style={{ fontSize: 12 }}>
                          关闭后仅同步上下架状态与计费价格，保留本站自定义展示信息
                        </Text>
                      </div>
                    </div>
                    <Switch checked={syncMetadata} onChange={setSyncMetadata} />
                  </div>

                  <Button
                    type="primary"
                    loading={saving}
                    onClick={() => void handleSaveConfig()}
                  >
                    保存配置并立即异步同步
                  </Button>
                </Space>
              ),
            },
          ]}
        />
      )}
    </Drawer>
  );
};

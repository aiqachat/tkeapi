/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useEffect, useState, useMemo } from 'react';
import {
  Table,
  Card,
  Button,
  Tag,
  Space,
  Typography,
  Modal,
  Form,
  Input,
  Switch,
  Tabs,
  InputNumber,
  Popconfirm,
  Tooltip,
  Upload,
  Empty,
  Grid,
  App,
} from 'antd';
import type { ColumnsType } from 'antd/es/table';
import {
  PlusOutlined,
  EditOutlined,
  DeleteOutlined,
  EyeOutlined,
  UploadOutlined,
  ApiOutlined,
  LinkOutlined,
  CopyOutlined,
  PlayCircleOutlined,
  AppstoreOutlined,
} from '@ant-design/icons';
import { useTranslation } from 'react-i18next';
import { adminRequest as request } from '../../../utils/request';
import type { TokenMarketingItem } from '../../../types';
import { useThemeStore } from '../../../store/theme';
import useSettingsStore from '../../../store/settings';
import { formatApiDateTime } from '../../../utils/timedisplay';
import ListPagination, { useListPager } from '../../../components/ListPagination';
import MobileCardList, { MobileCard, CardRow, CardActions } from '../../../components/MobileCardList';
import IconPicker from '../../../components/IconPicker';
import SmartSvgIcon from '../../../components/SmartSvgIcon';
import TokenMarketingGuideModal from '../../../components/TokenMarketingGuideModal';

const { Title, Text } = Typography;
const { useBreakpoint } = Grid;

const resolveLogoUrl = (logo?: string): string => {
  const raw = (logo || '').trim();
  if (!raw) return '';
  if (raw.startsWith('http://') || raw.startsWith('https://') || raw.startsWith('/') || raw.startsWith('data:')) {
    return raw;
  }
  return `/assets/icons/lobe/${raw}.svg`;
};

const SoftwareLogo: React.FC<{
  logo?: string;
  alt: string;
  boxSize?: number;
  imgSize?: number;
  radius?: number;
  bordered?: boolean;
  isLight: boolean;
}> = ({ logo, alt, boxSize = 36, imgSize = 24, radius = 10, bordered = true, isLight }) => {
  const src = resolveLogoUrl(logo);
  const [failedSrc, setFailedSrc] = useState<string | null>(null);
  const showImg = Boolean(src) && failedSrc !== src;

  return (
    <div
      style={{
        width: boxSize,
        height: boxSize,
        borderRadius: radius,
        background: bordered
          ? isLight
            ? '#f4f4f5'
            : 'rgba(255,255,255,0.06)'
          : 'transparent',
        border: bordered
          ? isLight
            ? '1px solid rgba(0,0,0,0.06)'
            : '1px solid rgba(255,255,255,0.1)'
          : 'none',
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'center',
        overflow: 'hidden',
        flexShrink: 0,
      }}
    >
      {showImg ? (
        <SmartSvgIcon
          src={src}
          alt={alt}
          style={{ width: imgSize, height: imgSize, objectFit: 'contain' }}
          onError={() => setFailedSrc(src)}
        />
      ) : (
        <AppstoreOutlined
          style={{ fontSize: Math.max(16, Math.round(imgSize * 0.75)), color: 'var(--text-secondary)' }}
        />
      )}
    </div>
  );
};

const isImageMediaUrl = (url?: string): boolean => {
  const raw = (url || '').trim();
  if (!raw) return false;
  if (/^data:image\//i.test(raw)) return true;
  const clean = raw.split(/[?#]/, 1)[0].toLowerCase();
  return /\.(png|jpe?g|gif|webp|avif|svg)$/.test(clean);
};

type IntegrationMode = 'api' | 'mcp';

const hasApiConfig = (
  item?: Pick<TokenMarketingItem, 'call_url' | 'video_tutorial'> | null
): boolean =>
  Boolean(item?.call_url?.trim()) || Boolean(item?.video_tutorial?.trim());

const hasMcpConfig = (
  item?: Pick<TokenMarketingItem, 'mcp_call_url' | 'mcp_video_tutorial'> | null
): boolean =>
  Boolean(item?.mcp_call_url?.trim()) || Boolean(item?.mcp_video_tutorial?.trim());

const getModeBadgeText = (api: boolean, mcp: boolean): string => {
  if (api && mcp) return 'API · MCP';
  if (mcp) return 'MCP';
  if (api) return 'API';
  return '';
};

const TokenMarketing: React.FC = () => {
  const { t } = useTranslation();
  const { message } = App.useApp();
  const siteName = useSettingsStore((s) => s.settings?.site?.name);
  const [items, setItems] = useState<TokenMarketingItem[]>([]);
  const [featureEnabled, setFeatureEnabled] = useState(false);
  const [togglingFeature, setTogglingFeature] = useState(false);
  const [loading, setLoading] = useState(false);
  const { page, pageSize, setPage, onChange } = useListPager();
  const screens = useBreakpoint();
  const isMobile = screens.md === false;
  const [isModalOpen, setIsModalOpen] = useState(false);
  const [editingItem, setEditingItem] = useState<TokenMarketingItem | null>(null);
  const [editModeTab, setEditModeTab] = useState<IntegrationMode>('api');
  const [previewItem, setPreviewItem] = useState<TokenMarketingItem | null>(null);
  const [previewMode, setPreviewMode] = useState<IntegrationMode>('api');
  const [uploadingLogo, setUploadingLogo] = useState(false);
  const [uploadingVideo, setUploadingVideo] = useState(false);
  const [uploadingMcpVideo, setUploadingMcpVideo] = useState(false);
  const [selectedIconName, setSelectedIconName] = useState<string | undefined>(undefined);
  const [form] = Form.useForm();
  const { themeMode } = useThemeStore();
  const isLight = themeMode === 'light';

  const watchedLogo = Form.useWatch('logo', form);
  const watchedTitle = Form.useWatch('title', form);
  const watchedCallUrl = Form.useWatch('call_url', form);
  const watchedVideo = Form.useWatch('video_tutorial', form);
  const watchedMcpCallUrl = Form.useWatch('mcp_call_url', form);
  const watchedMcpVideo = Form.useWatch('mcp_video_tutorial', form);

  const apiFormConfigured = Boolean(watchedCallUrl?.trim()) || Boolean(watchedVideo?.trim());
  const mcpFormConfigured = Boolean(watchedMcpCallUrl?.trim()) || Boolean(watchedMcpVideo?.trim());

  const fetchItems = async () => {
    try {
      setLoading(true);
      const res: any = await request.get('/token-marketing');
      if (res?.success) {
        setItems(res.data || []);
        setFeatureEnabled(Boolean(res.enabled));
      }
    } catch {
      message.error(t('marketing.tm_load_failed', '加载令牌营销配置失败'));
    } finally {
      setLoading(false);
    }
  };

  const handleToggleFeature = async (checked: boolean) => {
    const prev = featureEnabled;
    setFeatureEnabled(checked);
    try {
      setTogglingFeature(true);
      const res: any = await request.put('/token-marketing/settings', { enabled: checked });
      if (res?.success) {
        message.success(checked ? t('marketing.tm_toggle_on', '已开启令牌营销展示') : t('marketing.tm_toggle_off', '已关闭令牌营销展示'));
      } else {
        setFeatureEnabled(prev);
      }
    } catch {
      setFeatureEnabled(prev);
      message.error(t('marketing.tm_toggle_failed', '开关状态更新失败'));
    } finally {
      setTogglingFeature(false);
    }
  };

  useEffect(() => {
    fetchItems();
  }, []);

  useEffect(() => {
    const maxPage = Math.max(1, Math.ceil(items.length / pageSize));
    if (page > maxPage) setPage(maxPage);
  }, [items.length, page, pageSize, setPage]);

  const pagedItems = useMemo(
    () => items.slice((page - 1) * pageSize, page * pageSize),
    [items, page, pageSize]
  );

  const handleOpenPreview = (item: TokenMarketingItem) => {
    setPreviewItem(item);
    setPreviewMode(!hasApiConfig(item) && hasMcpConfig(item) ? 'mcp' : 'api');
  };

  const handleOpenModal = (item?: TokenMarketingItem) => {
    if (item) {
      setEditingItem(item);
      setSelectedIconName(undefined);
      setEditModeTab(!hasApiConfig(item) && hasMcpConfig(item) ? 'mcp' : 'api');
      form.setFieldsValue({
        title: item.title,
        logo: item.logo,
        call_url: item.call_url || '',
        video_tutorial: item.video_tutorial || '',
        mcp_call_url: item.mcp_call_url || '',
        mcp_video_tutorial: item.mcp_video_tutorial || '',
        sort_order: item.sort_order ?? 0,
        is_active: item.is_active === 1,
      });
    } else {
      setEditingItem(null);
      setSelectedIconName(undefined);
      setEditModeTab('api');
      form.resetFields();
      form.setFieldsValue({
        title: '',
        logo: '',
        call_url: '',
        video_tutorial: '',
        mcp_call_url: '',
        mcp_video_tutorial: '',
        sort_order: 0,
        is_active: true,
      });
    }
    setIsModalOpen(true);
  };

  const handleSave = async () => {
    try {
      const values = await form.validateFields();
      const payload = {
        title: values.title,
        logo: values.logo || '',
        call_url: values.call_url || '',
        video_tutorial: values.video_tutorial || '',
        image_text_tutorial: '',
        mcp_call_url: values.mcp_call_url || '',
        mcp_video_tutorial: values.mcp_video_tutorial || '',
        mcp_image_text_tutorial: '',
        sort_order: Number(values.sort_order) || 0,
        is_active: values.is_active ? 1 : 0,
      };

      if (editingItem) {
        const res: any = await request.put(`/token-marketing/${editingItem.id}`, payload);
        if (res?.success) {
          message.success(t('marketing.tm_update_success', '更新成功'));
          setIsModalOpen(false);
          fetchItems();
        }
      } else {
        const res: any = await request.post('/token-marketing', payload);
        if (res?.success) {
          message.success(t('marketing.tm_add_success', '添加成功'));
          setIsModalOpen(false);
          fetchItems();
        }
      }
    } catch (error: any) {
      if (!error?.errorFields) {
        message.error(error?.response?.data?.message || t('marketing.tm_save_failed', '保存失败'));
      }
    }
  };

  const handleDelete = async (id: number) => {
    try {
      const res: any = await request.delete(`/token-marketing/${id}`);
      if (res?.success) {
        message.success(t('marketing.tm_delete_success', '删除成功'));
        fetchItems();
      }
    } catch {
      message.error(t('marketing.tm_delete_failed', '删除失败'));
    }
  };

  const handleStatusChange = async (record: TokenMarketingItem, checked: boolean) => {
    const nextActive = checked ? 1 : 0;
    const prevItems = [...items];
    setItems((prev) =>
      prev.map((item) => (item.id === record.id ? { ...item, is_active: nextActive } : item))
    );
    try {
      await request.put(`/token-marketing/${record.id}`, { is_active: nextActive });
    } catch {
      setItems(prevItems);
      message.error(t('marketing.tm_status_update_failed', '状态更新失败'));
    }
  };

  const handleInlineSortChange = async (record: TokenMarketingItem, val: string) => {
    const parsed = parseInt(val.trim(), 10);
    const newSort = Number.isNaN(parsed) ? 0 : parsed;
    if (newSort === (record.sort_order ?? 0)) return;

    const prevItems = [...items];
    setItems((prev) =>
      prev
        .map((item) => (item.id === record.id ? { ...item, sort_order: newSort } : item))
        .sort((a, b) => (b.sort_order ?? 0) - (a.sort_order ?? 0) || a.id - b.id)
    );

    try {
      await request.put(`/token-marketing/${record.id}`, { sort_order: newSort });
    } catch {
      setItems(prevItems);
      message.error(t('marketing.tm_sort_update_failed', '排序更新失败'));
    }
  };

  const handleUploadFile = async (
    file: File,
    kind: 'logo' | 'api_video' | 'mcp_video'
  ) => {
    const formData = new FormData();
    formData.append('file', file);
    try {
      if (kind === 'logo') setUploadingLogo(true);
      if (kind === 'api_video') setUploadingVideo(true);
      if (kind === 'mcp_video') setUploadingMcpVideo(true);

      const res: any = await request.post('/token-marketing/upload', formData, {
        headers: { 'Content-Type': 'multipart/form-data' },
      });
      if (res?.success && res.url) {
        const isImage = file.type.startsWith('image/');
        if (kind === 'logo') {
          form.setFieldValue('logo', res.url);
          message.success(t('marketing.tm_logo_upload_success', 'Logo 上传成功'));
        } else if (kind === 'api_video') {
          form.setFieldValue('video_tutorial', res.url);
          message.success(
            isImage
              ? t('marketing.tm_image_upload_success', '图片上传成功')
              : t('marketing.tm_video_upload_success', '视频上传成功')
          );
        } else if (kind === 'mcp_video') {
          form.setFieldValue('mcp_video_tutorial', res.url);
          message.success(
            isImage
              ? t('marketing.tm_image_upload_success', '图片上传成功')
              : t('marketing.tm_video_upload_success', '视频上传成功')
          );
        }
      }
    } catch (error: any) {
      message.error(error?.response?.data?.message || t('marketing.tm_upload_failed', '上传失败'));
    } finally {
      if (kind === 'logo') setUploadingLogo(false);
      if (kind === 'api_video') setUploadingVideo(false);
      if (kind === 'mcp_video') setUploadingMcpVideo(false);
    }
  };

  const baseUrl = window.location.origin;
  const resolveCallUrl = (url?: string) => {
    if (!url) return '';
    return url.replace(/\{\{\s*base_url\s*\}\}/gi, baseUrl);
  };

  const handleCopyCallUrl = (resolved: string) => {
    const fallbackCopy = () => {
      const textarea = document.createElement('textarea');
      textarea.value = resolved;
      textarea.style.position = 'fixed';
      textarea.style.opacity = '0';
      document.body.appendChild(textarea);
      textarea.select();
      document.execCommand('copy');
      document.body.removeChild(textarea);
    };
    if (navigator.clipboard?.writeText) {
      navigator.clipboard.writeText(resolved).catch(fallbackCopy);
    } else {
      fallbackCopy();
    }
    message.success(t('marketing.tm_call_url_copied', '已复制调用网址'));
  };

  const renderTutorialTags = (record: TokenMarketingItem, alignRight = false) => {
    const hasApi = hasApiConfig(record);
    const hasMcp = hasMcpConfig(record);
    const mediaUrls = [record.video_tutorial?.trim(), record.mcp_video_tutorial?.trim()].filter(
      (u): u is string => Boolean(u)
    );
    const hasVideo = mediaUrls.some((u) => !isImageMediaUrl(u));
    const hasImage = mediaUrls.some((u) => isImageMediaUrl(u));
    if (!hasApi && !hasMcp) {
      return (
        <Text type="secondary" style={{ fontSize: 12 }}>
          {t('marketing.tm_no_tutorial_yet', '暂未填写教程')}
        </Text>
      );
    }
    return (
      <div
        style={{
          display: 'flex',
          flexWrap: 'wrap',
          gap: 4,
          justifyContent: alignRight ? 'flex-end' : 'flex-start',
        }}
      >
        {hasApi && (
          <Tag color="blue" style={{ margin: 0, borderRadius: 6, whiteSpace: 'nowrap' }}>
            {t('marketing.tm_tag_mode_api', 'API 接口')}
          </Tag>
        )}
        {hasMcp && (
          <Tag color="cyan" style={{ margin: 0, borderRadius: 6, whiteSpace: 'nowrap' }}>
            {t('marketing.tm_tag_mode_mcp', 'MCP 服务')}
          </Tag>
        )}
        {hasVideo && (
          <Tag color="purple" style={{ margin: 0, borderRadius: 6, whiteSpace: 'nowrap' }}>
            {t('marketing.tm_tag_video_tutorial', '视频教程')}
          </Tag>
        )}
        {hasImage && (
          <Tag color="geekblue" style={{ margin: 0, borderRadius: 6, whiteSpace: 'nowrap' }}>
            {t('marketing.tm_tag_image_tutorial', '图片教程')}
          </Tag>
        )}
      </div>
    );
  };

  const renderSortOrderPill = (record: TokenMarketingItem) => (
    <Text
      editable={{
        triggerType: ['text'],
        onChange: (val) => handleInlineSortChange(record, val),
      }}
      style={{
        fontSize: 12,
        fontFamily: 'monospace',
        fontWeight: 600,
        padding: '2px 8px',
        borderRadius: 6,
        background:
          (record.sort_order ?? 0) > 0
            ? 'rgba(59, 130, 246, 0.08)'
            : 'rgba(128, 128, 128, 0.06)',
        color:
          (record.sort_order ?? 0) > 0
            ? '#2563eb'
            : 'var(--text-secondary, #8c8c8c)',
        border:
          (record.sort_order ?? 0) > 0
            ? '1px solid rgba(59, 130, 246, 0.2)'
            : '1px solid rgba(128, 128, 128, 0.15)',
        display: 'inline-block',
        margin: 0,
      }}
    >
      {String(record.sort_order ?? 0)}
    </Text>
  );

  const columns: ColumnsType<TokenMarketingItem> = [
    {
      title: t('marketing.tm_col_software', '第三方软件 (Logo / 标题)'),
      dataIndex: 'title',
      key: 'title',
      width: 220,
      render: (text: string, record: TokenMarketingItem) => (
        <div style={{ display: 'flex', alignItems: 'center', gap: 12, minWidth: 0 }}>
          <SoftwareLogo logo={record.logo} alt={text} boxSize={36} imgSize={22} isLight={isLight} />
          <div style={{ display: 'flex', flexDirection: 'column', minWidth: 0, flex: 1 }}>
            <Text
              strong
              style={{
                fontSize: 14,
                overflow: 'hidden',
                textOverflow: 'ellipsis',
                whiteSpace: 'nowrap',
              }}
              title={text}
            >
              {text}
            </Text>
            {record.logo && (
              <Text
                type="secondary"
                style={{
                  fontSize: 11,
                  overflow: 'hidden',
                  textOverflow: 'ellipsis',
                  whiteSpace: 'nowrap',
                }}
                title={record.logo}
              >
                {record.logo}
              </Text>
            )}
          </div>
        </div>
      ),
    },
    {
      title: t('marketing.tm_col_call_url', '调用网址'),
      dataIndex: 'call_url',
      key: 'call_url',
      width: 280,
      render: (_: string, record: TokenMarketingItem) => {
        const apiUrl = resolveCallUrl(record.call_url);
        const mcpUrl = resolveCallUrl(record.mcp_call_url);
        if (!apiUrl && !mcpUrl) {
          return <Text type="secondary">-</Text>;
        }
        return (
          <div style={{ display: 'flex', flexDirection: 'column', gap: 4, minWidth: 0 }}>
            {apiUrl && (
              <div style={{ display: 'flex', alignItems: 'center', gap: 6, minWidth: 0 }}>
                <Tag color="blue" style={{ margin: 0, fontSize: 11, lineHeight: '16px', padding: '0 5px', flexShrink: 0 }}>
                  API
                </Tag>
                <Text
                  style={{
                    fontFamily: 'monospace',
                    fontSize: 12,
                    flex: 1,
                    minWidth: 0,
                    overflow: 'hidden',
                    textOverflow: 'ellipsis',
                    whiteSpace: 'nowrap',
                  }}
                  title={apiUrl}
                >
                  {apiUrl}
                </Text>
                <Tooltip title={t('marketing.tm_copy_call_url', '复制调用网址')}>
                  <Button
                    type="text"
                    size="small"
                    style={{ flexShrink: 0 }}
                    icon={<CopyOutlined style={{ fontSize: 12 }} />}
                    onClick={() => handleCopyCallUrl(apiUrl)}
                  />
                </Tooltip>
              </div>
            )}
            {mcpUrl && (
              <div style={{ display: 'flex', alignItems: 'center', gap: 6, minWidth: 0 }}>
                <Tag color="cyan" style={{ margin: 0, fontSize: 11, lineHeight: '16px', padding: '0 5px', flexShrink: 0 }}>
                  MCP
                </Tag>
                <Text
                  style={{
                    fontFamily: 'monospace',
                    fontSize: 12,
                    flex: 1,
                    minWidth: 0,
                    overflow: 'hidden',
                    textOverflow: 'ellipsis',
                    whiteSpace: 'nowrap',
                  }}
                  title={mcpUrl}
                >
                  {mcpUrl}
                </Text>
                <Tooltip title={t('marketing.tm_copy_call_url', '复制调用网址')}>
                  <Button
                    type="text"
                    size="small"
                    style={{ flexShrink: 0 }}
                    icon={<CopyOutlined style={{ fontSize: 12 }} />}
                    onClick={() => handleCopyCallUrl(mcpUrl)}
                  />
                </Tooltip>
              </div>
            )}
          </div>
        );
      },
    },
    {
      title: t('marketing.tm_col_tutorials', '已配教程项'),
      key: 'content_summary',
      width: 210,
      render: (_: unknown, record: TokenMarketingItem) => renderTutorialTags(record),
    },
    {
      title: t('common.status'),
      dataIndex: 'is_active',
      key: 'is_active',
      width: 84,
      align: 'center',
      render: (val: number, record: TokenMarketingItem) => (
        <Switch
          size="small"
          checked={val === 1}
          onChange={(checked) => handleStatusChange(record, checked)}
        />
      ),
    },
    {
      title: t('marketing.tm_col_updated_at', '更新时间'),
      dataIndex: 'updated_at',
      key: 'updated_at',
      width: 164,
      render: (text: string) => (
        <Text type="secondary" className="whitespace-nowrap" style={{ fontSize: 13 }}>
          {formatApiDateTime(text)}
        </Text>
      ),
    },
    {
      title: t('marketing.tm_col_sort_order', '排序'),
      dataIndex: 'sort_order',
      key: 'sort_order',
      width: 88,
      align: 'center',
      render: (_: unknown, record: TokenMarketingItem) => renderSortOrderPill(record),
    },
    {
      title: t('common.actions'),
      key: 'actions',
      width: 112,
      align: 'center',
      fixed: 'right',
      render: (_: unknown, record: TokenMarketingItem) => (
        <Space size={2} style={{ whiteSpace: 'nowrap' }}>
          <Tooltip title={t('marketing.tm_preview_modal_tooltip', '预览弹窗效果')}>
            <Button
              type="text"
              size="small"
              icon={<EyeOutlined />}
              onClick={() => handleOpenPreview(record)}
            />
          </Tooltip>
          <Tooltip title={t('common.edit')}>
            <Button
              type="text"
              size="small"
              icon={<EditOutlined />}
              onClick={() => handleOpenModal(record)}
            />
          </Tooltip>
          <Popconfirm
            title={t('marketing.tm_delete_confirm', '确定删除该软件营销配置吗？')}
            onConfirm={() => handleDelete(record.id)}
            okText={t('common.ok')}
            cancelText={t('common.cancel')}
            okButtonProps={{ danger: true }}
          >
            <Tooltip title={t('common.delete')}>
              <Button type="text" size="small" danger icon={<DeleteOutlined />} />
            </Tooltip>
          </Popconfirm>
        </Space>
      ),
    },
  ];

  const activePreviewItems = useMemo(
    () => items.filter((item) => item.is_active === 1),
    [items]
  );

  const emptyNode = (
    <Empty
      image={Empty.PRESENTED_IMAGE_SIMPLE}
      description={t('marketing.tm_empty_desc', '暂无令牌营销配置，点击右上角「添加软件配置」开始创建')}
    />
  );

  return (
    <div style={{ paddingBottom: isMobile ? 24 : 40 }}>
      {/* 顶部标题与全局操作栏 */}
      <div
        style={{
          marginBottom: isMobile ? 14 : 20,
          display: 'flex',
          flexDirection: isMobile ? 'column' : 'row',
          justifyContent: 'space-between',
          alignItems: isMobile ? 'stretch' : 'center',
          flexWrap: 'wrap',
          gap: isMobile ? 12 : 16,
        }}
      >
        <div style={{ flex: isMobile ? undefined : '1 1 320px', minWidth: 0 }}>
          <Title
            level={isMobile ? 4 : 2}
            style={{
              margin: 0,
              fontWeight: 700,
              letterSpacing: '-0.02em',
              lineHeight: 1.3,
            }}
          >
            {t('menu.token_marketing')}
          </Title>
          <Text
            type="secondary"
            style={{
              display: 'block',
              marginTop: 4,
              fontSize: isMobile ? 12.5 : 14,
              lineHeight: 1.55,
            }}
          >
            {t('marketing.tm_page_desc', '配置在「令牌管理」页面展示的第三方软件图标与名称，支持分别配置 API 接口对接（自定义模型）与 MCP 服务对接的调用地址及教程。')}
          </Text>
        </div>

        <div
          style={{
            display: 'flex',
            alignItems: 'center',
            justifyContent: isMobile ? 'space-between' : 'flex-end',
            flexWrap: 'wrap',
            gap: 10,
            flexShrink: 0,
          }}
        >
          <div
            style={{
              display: 'inline-flex',
              alignItems: 'center',
              justifyContent: 'space-between',
              gap: 10,
              padding: isMobile ? '5px 10px' : '6px 14px',
              borderRadius: 8,
              border: isLight ? '1px solid #e4e4e7' : '1px solid #27272a',
              background: isLight ? '#fafafa' : 'rgba(255,255,255,0.03)',
              whiteSpace: 'nowrap',
              flex: isMobile ? '1 1 auto' : undefined,
            }}
          >
            <Text style={{ fontSize: 13, fontWeight: 500, whiteSpace: 'nowrap' }}>
              {t('marketing.tm_frontend_switch', '前端展示开关')}
            </Text>
            <Switch
              size={isMobile ? 'small' : 'default'}
              checked={featureEnabled}
              loading={togglingFeature}
              onChange={handleToggleFeature}
              checkedChildren={t('marketing.tm_switch_on', '已开启')}
              unCheckedChildren={t('marketing.tm_switch_off', '已关闭')}
            />
          </div>
          <Button
            type="primary"
            icon={<PlusOutlined />}
            onClick={() => handleOpenModal()}
            style={{
              whiteSpace: 'nowrap',
              flex: isMobile ? '1 1 auto' : undefined,
            }}
          >
            {t('marketing.tm_add_software', '添加软件配置')}
          </Button>
        </div>
      </div>

      {/* 令牌管理页展示效果实时预览栏 */}
      {activePreviewItems.length > 0 && (
        <Card
          variant="borderless"
          styles={{ body: { padding: isMobile ? '12px' : '14px 18px' } }}
          style={{
            marginBottom: isMobile ? 12 : 16,
            borderRadius: 12,
            border: isLight ? '1px solid #e4e4e7' : '1px solid #27272a',
            background: isLight ? '#fafafa' : 'rgba(255,255,255,0.02)',
          }}
        >
          <div
            style={{
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'space-between',
              flexWrap: 'wrap',
              gap: 8,
              marginBottom: 10,
            }}
          >
            <Text type="secondary" style={{ fontSize: 12, fontWeight: 500, lineHeight: 1.5 }}>
              {t('marketing.tm_preview_bar_title', '「令牌管理」页面展示区实时预览（点击图标可预览教程弹窗）：')}
            </Text>
            {!featureEnabled && (
              <Tag
                variant="filled"
                style={{
                  margin: 0,
                  fontSize: 12,
                  whiteSpace: 'normal',
                  height: 'auto',
                  lineHeight: 1.45,
                  padding: '2px 8px',
                }}
              >
                {t('marketing.tm_preview_bar_disabled_hint', '当前前端展示开关已关闭，「令牌管理」页面暂不展示')}
              </Tag>
            )}
          </div>
          <div
            style={
              isMobile
                ? {
                    display: 'flex',
                    alignItems: 'stretch',
                    gap: 10,
                    flexWrap: 'nowrap',
                    overflowX: 'auto',
                    paddingBottom: 4,
                    WebkitOverflowScrolling: 'touch',
                  }
                : {
                    display: 'flex',
                    alignItems: 'flex-start',
                    gap: '8px 6px',
                    flexWrap: 'wrap',
                  }
            }
          >
            {activePreviewItems.map((item) => {
              const modeBadge = getModeBadgeText(hasApiConfig(item), hasMcpConfig(item));
              return (
              <div
                key={item.id}
                onClick={() => handleOpenPreview(item)}
                style={{
                  display: 'flex',
                  flexDirection: 'column',
                  alignItems: 'center',
                  justifyContent: 'center',
                  gap: 3,
                  padding: '4px 4px',
                  minWidth: 54,
                  flexShrink: 0,
                  borderRadius: 8,
                  cursor: 'pointer',
                  background: 'transparent',
                  border: 'none',
                  transition: 'transform 0.18s ease, opacity 0.18s ease',
                }}
              >
                <SoftwareLogo
                  logo={item.logo}
                  alt={item.title}
                  boxSize={36}
                  imgSize={32}
                  radius={9}
                  bordered={false}
                  isLight={isLight}
                />
                <Text
                  style={{
                    fontSize: 10,
                    fontWeight: 500,
                    lineHeight: 1.2,
                    textAlign: 'center',
                    maxWidth: 68,
                    overflow: 'hidden',
                    textOverflow: 'ellipsis',
                    whiteSpace: 'nowrap',
                  }}
                  title={item.title}
                >
                  {item.title}
                </Text>
                {modeBadge && (
                  <Text
                    type="secondary"
                    style={{
                      fontSize: 9,
                      lineHeight: 1.1,
                      letterSpacing: '0.02em',
                      opacity: 0.6,
                    }}
                  >
                    {modeBadge}
                  </Text>
                )}
              </div>
              );
            })}
          </div>
        </Card>
      )}

      {/* 列表主区域：移动端卡片列表 / PC 端自适应防错版表格 */}
      {isMobile ? (
        !loading && items.length === 0 ? (
          <Card
            variant="borderless"
            styles={{ body: { padding: '32px 16px' } }}
            style={{
              borderRadius: 12,
              border: isLight ? '1px solid #e4e4e7' : '1px solid #27272a',
            }}
          >
            {emptyNode}
          </Card>
        ) : (
          <MobileCardList<TokenMarketingItem>
            dataSource={pagedItems}
            loading={loading}
            rowKey="id"
            pagination={
              items.length > 0
                ? {
                    current: page,
                    pageSize,
                    total: items.length,
                    onChange,
                    showQuickJumper: false,
                    showSizeChanger: false,
                  }
                : false
            }
            renderCard={(record) => {
              const resolvedApiUrl = resolveCallUrl(record.call_url);
              const resolvedMcpUrl = resolveCallUrl(record.mcp_call_url);
              const urlEntries = [
                resolvedApiUrl ? { tag: 'API', color: 'blue' as const, url: resolvedApiUrl } : null,
                resolvedMcpUrl ? { tag: 'MCP', color: 'cyan' as const, url: resolvedMcpUrl } : null,
              ].filter((x): x is { tag: string; color: 'blue' | 'cyan'; url: string } => Boolean(x));
              return (
                <MobileCard
                  title={
                    <div style={{ display: 'flex', alignItems: 'center', gap: 10, minWidth: 0 }}>
                      <SoftwareLogo
                        logo={record.logo}
                        alt={record.title}
                        boxSize={36}
                        imgSize={22}
                        isLight={isLight}
                      />
                      <div style={{ display: 'flex', flexDirection: 'column', minWidth: 0, flex: 1 }}>
                        <Text
                          strong
                          style={{
                            fontSize: 14.5,
                            lineHeight: 1.35,
                            overflow: 'hidden',
                            textOverflow: 'ellipsis',
                            whiteSpace: 'nowrap',
                          }}
                        >
                          {record.title}
                        </Text>
                        {record.logo && (
                          <Text
                            type="secondary"
                            style={{
                              fontSize: 11,
                              fontWeight: 400,
                              overflow: 'hidden',
                              textOverflow: 'ellipsis',
                              whiteSpace: 'nowrap',
                            }}
                          >
                            {record.logo}
                          </Text>
                        )}
                      </div>
                    </div>
                  }
                  extra={
                    <Switch
                      size="small"
                      checked={record.is_active === 1}
                      onChange={(checked) => handleStatusChange(record, checked)}
                    />
                  }
                >
                  {urlEntries.map((entry) => (
                    <div
                      key={entry.tag}
                      style={{
                        display: 'flex',
                        alignItems: 'center',
                        gap: 6,
                        padding: '6px 8px',
                        marginBottom: 6,
                        borderRadius: 8,
                        background: isLight ? '#f4f4f5' : 'rgba(255,255,255,0.04)',
                        border: isLight
                          ? '1px solid rgba(0,0,0,0.05)'
                          : '1px solid rgba(255,255,255,0.08)',
                        minWidth: 0,
                      }}
                    >
                      <Tag
                        color={entry.color}
                        style={{ margin: 0, fontSize: 10.5, lineHeight: '16px', padding: '0 5px', flexShrink: 0 }}
                      >
                        {entry.tag}
                      </Tag>
                      <Text
                        style={{
                          fontFamily: 'monospace',
                          fontSize: 12,
                          flex: 1,
                          minWidth: 0,
                          overflow: 'hidden',
                          textOverflow: 'ellipsis',
                          whiteSpace: 'nowrap',
                        }}
                      >
                        {entry.url}
                      </Text>
                      <Button
                        type="text"
                        size="small"
                        style={{ flexShrink: 0, padding: '0 4px', height: 22 }}
                        icon={<CopyOutlined style={{ fontSize: 12 }} />}
                        onClick={() => handleCopyCallUrl(entry.url)}
                      />
                    </div>
                  ))}

                  <CardRow compact label={t('marketing.tm_col_tutorials', '已配教程项')}>
                    {renderTutorialTags(record, true)}
                  </CardRow>
                  <CardRow compact label={t('marketing.tm_col_sort_order', '排序')}>
                    {renderSortOrderPill(record)}
                  </CardRow>
                  <CardRow compact label={t('marketing.tm_col_updated_at', '更新时间')}>
                    <Text type="secondary" className="whitespace-nowrap" style={{ fontSize: 12 }}>
                      {formatApiDateTime(record.updated_at)}
                    </Text>
                  </CardRow>

                  <CardActions>
                    <Button
                      size="small"
                      icon={<EyeOutlined />}
                      onClick={() => handleOpenPreview(record)}
                    >
                      {t('common.preview', '预览')}
                    </Button>
                    <Button
                      size="small"
                      icon={<EditOutlined />}
                      onClick={() => handleOpenModal(record)}
                    >
                      {t('common.edit')}
                    </Button>
                    <Popconfirm
                      title={t('marketing.tm_delete_confirm', '确定删除该软件营销配置吗？')}
                      onConfirm={() => handleDelete(record.id)}
                      okText={t('common.ok')}
                      cancelText={t('common.cancel')}
                      okButtonProps={{ danger: true }}
                    >
                      <Button size="small" danger icon={<DeleteOutlined />}>
                        {t('common.delete')}
                      </Button>
                    </Popconfirm>
                  </CardActions>
                </MobileCard>
              );
            }}
          />
        )
      ) : (
        <Card
          variant="borderless"
          styles={{ body: { padding: 0 } }}
          style={{
            borderRadius: 12,
            overflow: 'hidden',
            border: isLight ? '1px solid #e4e4e7' : '1px solid #27272a',
          }}
        >
          <Table
            className="[&_.ant-table-thead>tr>th]:whitespace-nowrap"
            columns={columns}
            dataSource={pagedItems}
            rowKey="id"
            loading={loading}
            pagination={false}
            scroll={{ x: 1118 }}
            locale={{ emptyText: emptyNode }}
          />
          {items.length > 0 && (
            <div
              style={{
                padding: '12px 16px',
                borderTop: isLight ? '1px solid #f0f0f0' : '1px solid #27272a',
                display: 'flex',
                justifyContent: 'flex-end',
              }}
            >
              <ListPagination
                total={items.length}
                current={page}
                pageSize={pageSize}
                onChange={onChange}
              />
            </div>
          )}
        </Card>
      )}

      {/* 添加 / 编辑弹窗 */}
      <Modal
        title={
          editingItem
            ? t('marketing.tm_modal_edit_title', '编辑令牌营销配置')
            : t('marketing.tm_modal_add_title', '添加令牌营销配置')
        }
        open={isModalOpen}
        onOk={handleSave}
        onCancel={() => setIsModalOpen(false)}
        width={isMobile ? 'calc(100vw - 24px)' : 820}
        style={{ maxWidth: '100%', top: isMobile ? 16 : undefined }}
        okText={t('common.save')}
        cancelText={t('common.cancel')}
        destroyOnHidden
        styles={{
          body: {
            paddingTop: 14,
            maxHeight: isMobile ? 'calc(100vh - 150px)' : '72vh',
            overflowY: 'auto',
          },
        }}
      >
        <Form form={form} layout="vertical">
          <div
            style={{
              display: 'grid',
              gridTemplateColumns: isMobile ? '1fr' : 'minmax(0, 1fr) 220px',
              gap: 16,
              marginBottom: isMobile ? 16 : 0,
            }}
          >
            <div style={{ minWidth: 0 }}>
              <Form.Item
                name="title"
                label={t('marketing.tm_form_title_label', '第三方软件名称（显示在 Logo 下方）')}
                rules={[{ required: true, message: t('marketing.tm_form_title_required', '请输入第三方软件名称标题') }]}
              >
                <Input placeholder={t('marketing.tm_form_title_placeholder', '例如：Cherry Studio / Grok Build / ChatBox / 沉浸式翻译')} />
              </Form.Item>

              <Form.Item
                label={t('marketing.tm_form_logo_label', '第三方软件 Logo')}
                extra={t('marketing.tm_form_logo_extra', '支持直接上传图片、从内置图标库选择，或填入图片 URL 地址')}
                style={{ marginBottom: isMobile ? 0 : 16 }}
              >
                <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
                  <div style={{ display: 'flex', gap: 8, flexWrap: isMobile ? 'wrap' : 'nowrap' }}>
                    <Form.Item name="logo" noStyle>
                      <Input
                        style={{ flex: 1, minWidth: 0 }}
                        placeholder={t('marketing.tm_form_logo_placeholder', '图标 URL（如 /assets/... 或 https://...）')}
                      />
                    </Form.Item>
                    <Upload
                      accept="image/*"
                      showUploadList={false}
                      beforeUpload={(file) => {
                        handleUploadFile(file, 'logo');
                        return false;
                      }}
                    >
                      <Button icon={<UploadOutlined />} loading={uploadingLogo}>
                        {t('marketing.tm_upload_image', '上传图片')}
                      </Button>
                    </Upload>
                  </div>
                  <div
                    style={{
                      display: 'flex',
                      flexDirection: isMobile ? 'column' : 'row',
                      alignItems: isMobile ? 'stretch' : 'center',
                      gap: isMobile ? 4 : 8,
                    }}
                  >
                    <Text type="secondary" style={{ fontSize: 12, flexShrink: 0 }}>
                      {t('marketing.tm_pick_from_icon_lib', '或从图标库选择：')}
                    </Text>
                    <div style={{ flex: 1, minWidth: 0 }}>
                      <IconPicker
                        value={selectedIconName}
                        placeholder={t('marketing.tm_icon_picker_placeholder', '点击从内置 AI/软件图标库选取...')}
                        onChange={(ic) => {
                          if (ic) {
                            setSelectedIconName(ic.name);
                            const logoPath = ic.file_path || `/assets/icons/lobe/${ic.name}.svg`;
                            form.setFieldValue('logo', logoPath);
                            if (!form.getFieldValue('title')?.trim()) {
                              form.setFieldValue('title', ic.title || ic.name);
                            }
                          } else {
                            setSelectedIconName(undefined);
                          }
                        }}
                      />
                    </div>
                  </div>
                </div>
              </Form.Item>
            </div>

            {/* 入口展示卡片预览 */}
            <div
              style={{
                borderRadius: 12,
                border: isLight ? '1px dashed #d4d4d8' : '1px dashed #3f3f46',
                background: isLight ? '#fafafa' : 'rgba(255,255,255,0.02)',
                display: 'flex',
                flexDirection: 'column',
                alignItems: 'center',
                justifyContent: 'center',
                padding: isMobile ? 12 : 16,
                gap: 8,
              }}
            >
              <Text type="secondary" style={{ fontSize: 12 }}>
                {t('marketing.tm_icon_preview_title', '入口图标预览')}
              </Text>
              <div
                style={{
                  display: 'flex',
                  flexDirection: 'column',
                  alignItems: 'center',
                  justifyContent: 'center',
                  gap: 6,
                  padding: '10px 18px',
                  borderRadius: 10,
                  maxWidth: '100%',
                  background: isLight ? '#ffffff' : 'rgba(255,255,255,0.05)',
                  border: isLight
                    ? '1px solid rgba(0,0,0,0.08)'
                    : '1px solid rgba(255,255,255,0.1)',
                }}
              >
                <SoftwareLogo
                  logo={watchedLogo}
                  alt={watchedTitle?.trim() || 'preview'}
                  boxSize={36}
                  imgSize={32}
                  radius={8}
                  bordered={false}
                  isLight={isLight}
                />
                <Text
                  style={{
                    fontSize: 12,
                    fontWeight: 500,
                    maxWidth: 140,
                    overflow: 'hidden',
                    textOverflow: 'ellipsis',
                    whiteSpace: 'nowrap',
                  }}
                >
                  {watchedTitle?.trim() || t('marketing.tm_icon_preview_fallback', '软件标题')}
                </Text>
                {getModeBadgeText(apiFormConfigured, mcpFormConfigured) && (
                  <Text
                    type="secondary"
                    style={{ fontSize: 10, lineHeight: 1.1, letterSpacing: '0.02em', opacity: 0.78 }}
                  >
                    {getModeBadgeText(apiFormConfigured, mcpFormConfigured)}
                  </Text>
                )}
              </div>
            </div>
          </div>

          <div
            style={{
              marginBottom: 16,
              padding: isMobile ? '8px 12px 4px' : '10px 16px 6px',
              borderRadius: 10,
              border: isLight ? '1px solid #e4e4e7' : '1px solid #27272a',
              background: isLight ? '#fafafa' : 'rgba(255,255,255,0.02)',
            }}
          >
            <Tabs
              activeKey={editModeTab}
              onChange={(key) => setEditModeTab(key as IntegrationMode)}
              size={isMobile ? 'small' : 'middle'}
              items={[
                {
                  key: 'api',
                  forceRender: true,
                  label: (
                    <Space size={6}>
                      <LinkOutlined style={{ color: '#2563eb' }} />
                      <span>{t('marketing.tm_tab_api', 'API 接口对接（自定义模型）')}</span>
                      {apiFormConfigured && (
                        <Tag color="blue" style={{ margin: 0, fontSize: 11, lineHeight: '16px', padding: '0 5px' }}>
                          {t('marketing.tm_tab_configured', '已配置')}
                        </Tag>
                      )}
                    </Space>
                  ),
                  children: (
                    <div>
                      <Text type="secondary" style={{ display: 'block', fontSize: 12, marginBottom: 12 }}>
                        {t('marketing.tm_tab_api_hint', '适用于支持添加自定义模型（OpenAI / Anthropic 兼容协议）的客户端或工作流工具；如该工具仅支持 MCP 可留空。')}
                      </Text>

                      <Form.Item
                        name="call_url"
                        label={
                          <Space size={6}>
                            <LinkOutlined style={{ color: '#2563eb' }} />
                            <span>{t('marketing.tm_form_api_url_label', '1. API 调用网址')}</span>
                          </Space>
                        }
                        extra={t('marketing.tm_form_api_url_extra', '填写第三方软件自定义模型对接的 API 地址。可使用 {{base_url}} 动态代表当前站点地址。', { base_url: '{{base_url}}' })}
                      >
                        <Input placeholder={t('marketing.tm_form_api_url_placeholder', '例如：{{base_url}}/v1 或 {{base_url}}/v1/chat/completions', { base_url: '{{base_url}}' })} />
                      </Form.Item>

                      <Form.Item
                        label={
                          <Space size={6}>
                            <PlayCircleOutlined style={{ color: '#7c3aed' }} />
                            <span>{t('marketing.tm_form_video_label', '2. 视频教程')}</span>
                          </Space>
                        }
                        extra={t('marketing.tm_form_video_extra', '支持直接上传视频（MP4/WebM/MOV，≤100MB）或图片（PNG/JPG/GIF/WebP，≤10MB），也可填写视频直链、图片 URL 或 Bilibili/YouTube 嵌入地址。')}
                        style={{ marginBottom: 12 }}
                      >
                        <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
                          <div style={{ display: 'flex', gap: 8, flexWrap: isMobile ? 'wrap' : 'nowrap' }}>
                            <Form.Item name="video_tutorial" noStyle>
                              <Input
                                allowClear
                                style={{ flex: 1, minWidth: 0 }}
                                placeholder={t('marketing.tm_form_video_placeholder', '输入视频/图片教程 URL 或点击右侧上传视频/图片')}
                              />
                            </Form.Item>
                            <Upload
                              accept="video/*,image/png,image/jpeg,image/gif,image/webp"
                              showUploadList={false}
                              beforeUpload={(file) => {
                                handleUploadFile(file, 'api_video');
                                return false;
                              }}
                            >
                              <Button icon={<UploadOutlined />} loading={uploadingVideo}>
                                {t('marketing.tm_upload_video', '上传视频/图片')}
                              </Button>
                            </Upload>
                          </div>
                          {isImageMediaUrl(watchedVideo) && (
                            <div
                              style={{
                                padding: 8,
                                borderRadius: 8,
                                border: isLight ? '1px solid #e4e4e7' : '1px solid #27272a',
                                background: isLight ? '#ffffff' : 'rgba(255,255,255,0.03)',
                                display: 'inline-flex',
                                alignItems: 'center',
                                width: 'fit-content',
                                maxWidth: '100%',
                              }}
                            >
                              <img
                                src={watchedVideo.trim()}
                                alt="tutorial"
                                style={{
                                  maxWidth: '100%',
                                  maxHeight: 140,
                                  borderRadius: 6,
                                  objectFit: 'contain',
                                  display: 'block',
                                }}
                              />
                            </div>
                          )}
                        </div>
                      </Form.Item>
                    </div>
                  ),
                },
                {
                  key: 'mcp',
                  forceRender: true,
                  label: (
                    <Space size={6}>
                      <ApiOutlined style={{ color: '#0891b2' }} />
                      <span>{t('marketing.tm_tab_mcp', 'MCP 服务对接')}</span>
                      {mcpFormConfigured && (
                        <Tag color="cyan" style={{ margin: 0, fontSize: 11, lineHeight: '16px', padding: '0 5px' }}>
                          {t('marketing.tm_tab_configured', '已配置')}
                        </Tag>
                      )}
                    </Space>
                  ),
                  children: (
                    <div>
                      <Text type="secondary" style={{ display: 'block', fontSize: 12, marginBottom: 12 }}>
                        {t('marketing.tm_tab_mcp_hint', '适用于连接本站点 MCP 协议服务（Streamable HTTP / OAuth / Bearer）的 AI 智能体工具；如该工具仅支持 API 对接可留空。')}
                      </Text>

                      <Form.Item
                        name="mcp_call_url"
                        label={
                          <Space size={6}>
                            <ApiOutlined style={{ color: '#0891b2' }} />
                            <span>{t('marketing.tm_form_mcp_url_label', '1. MCP 服务地址')}</span>
                          </Space>
                        }
                        extra={t('marketing.tm_form_mcp_url_extra', '填写本站点 MCP 协议服务端点地址。推荐使用 {{base_url}}/mcp 动态适配当前站点域名。', { base_url: '{{base_url}}' })}
                      >
                        <Input placeholder={t('marketing.tm_form_mcp_url_placeholder', '例如：{{base_url}}/mcp', { base_url: '{{base_url}}' })} />
                      </Form.Item>

                      <Form.Item
                        label={
                          <Space size={6}>
                            <PlayCircleOutlined style={{ color: '#7c3aed' }} />
                            <span>{t('marketing.tm_form_video_label', '2. 视频教程')}</span>
                          </Space>
                        }
                        extra={t('marketing.tm_form_video_extra', '支持直接上传视频（MP4/WebM/MOV，≤100MB）或图片（PNG/JPG/GIF/WebP，≤10MB），也可填写视频直链、图片 URL 或 Bilibili/YouTube 嵌入地址。')}
                        style={{ marginBottom: 12 }}
                      >
                        <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
                          <div style={{ display: 'flex', gap: 8, flexWrap: isMobile ? 'wrap' : 'nowrap' }}>
                            <Form.Item name="mcp_video_tutorial" noStyle>
                              <Input
                                allowClear
                                style={{ flex: 1, minWidth: 0 }}
                                placeholder={t('marketing.tm_form_video_placeholder', '输入视频/图片教程 URL 或点击右侧上传视频/图片')}
                              />
                            </Form.Item>
                            <Upload
                              accept="video/*,image/png,image/jpeg,image/gif,image/webp"
                              showUploadList={false}
                              beforeUpload={(file) => {
                                handleUploadFile(file, 'mcp_video');
                                return false;
                              }}
                            >
                              <Button icon={<UploadOutlined />} loading={uploadingMcpVideo}>
                                {t('marketing.tm_upload_video', '上传视频/图片')}
                              </Button>
                            </Upload>
                          </div>
                          {isImageMediaUrl(watchedMcpVideo) && (
                            <div
                              style={{
                                padding: 8,
                                borderRadius: 8,
                                border: isLight ? '1px solid #e4e4e7' : '1px solid #27272a',
                                background: isLight ? '#ffffff' : 'rgba(255,255,255,0.03)',
                                display: 'inline-flex',
                                alignItems: 'center',
                                width: 'fit-content',
                                maxWidth: '100%',
                              }}
                            >
                              <img
                                src={watchedMcpVideo.trim()}
                                alt="mcp-tutorial"
                                style={{
                                  maxWidth: '100%',
                                  maxHeight: 140,
                                  borderRadius: 6,
                                  objectFit: 'contain',
                                  display: 'block',
                                }}
                              />
                            </div>
                          )}
                        </div>
                      </Form.Item>
                    </div>
                  ),
                },
              ]}
            />
          </div>

          <div
            style={{
              display: 'flex',
              flexWrap: 'wrap',
              gap: isMobile ? 16 : 32,
              alignItems: 'center',
              padding: '12px 16px',
              background: isLight ? '#fafafa' : 'rgba(255,255,255,0.02)',
              borderRadius: 8,
            }}
          >
            <Form.Item
              name="sort_order"
              label={t('marketing.tm_form_sort_label', '排序权重（越大越靠前）')}
              style={{ marginBottom: 0 }}
            >
              <InputNumber style={{ width: 140 }} placeholder={t('marketing.tm_form_sort_placeholder', '默认 0')} />
            </Form.Item>

            <Form.Item
              name="is_active"
              label={t('marketing.tm_form_active_label', '立即启用展示')}
              valuePropName="checked"
              style={{ marginBottom: 0 }}
            >
              <Switch />
            </Form.Item>
          </div>
        </Form>
      </Modal>

      {/* 预览弹窗（与「令牌管理」用户端共用同一套双栏引导视图） */}
      <TokenMarketingGuideModal
        open={Boolean(previewItem)}
        item={previewItem}
        mode={previewMode}
        onModeChange={setPreviewMode}
        onClose={() => setPreviewItem(null)}
        isLight={isLight}
        isMobile={isMobile}
        siteName={siteName}
        baseUrl={baseUrl}
        isPreview
      />
    </div>
  );
};

export default TokenMarketing;

/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia 
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useState, useEffect, useMemo } from 'react';
import { Modal, Table, Button, Space, Form, Input, InputNumber, Switch, message, Popconfirm, Tag, Select, Tooltip } from 'antd';
import { PlusOutlined, EditOutlined, DeleteOutlined } from '@ant-design/icons';
import { useTranslation } from 'react-i18next';
import { adminRequest as request } from '../../utils/request';
import { splitChannelCategories } from '../../utils/channelCategory';
import type { ChannelCategory } from '../../types';

interface ChannelCategoryManagerProps {
  visible: boolean;
  onClose: () => void;
  onUpdate: () => void;
  mode?: 'category' | 'provider';
}

type CategoryTreeRow = ChannelCategory & { children?: ChannelCategory[] };

const ChannelCategoryManager: React.FC<ChannelCategoryManagerProps> = ({
  visible,
  onClose,
  onUpdate,
  mode = 'category',
}) => {
  const { t, i18n } = useTranslation();
  const isEn = i18n.language === 'en';
  const isProvider = mode === 'provider';
  const apiBase = isProvider ? '/channel-configs/providers' : '/channel-categories';
  const [items, setItems] = useState<ChannelCategory[]>([]);
  const [loading, setLoading] = useState(false);
  const [isEditModalVisible, setIsEditModalVisible] = useState(false);
  const [editingItem, setEditingItem] = useState<ChannelCategory | null>(null);
  const [expandedRowKeys, setExpandedRowKeys] = useState<number[]>([]);
  const [form] = Form.useForm();

  const { level1, childrenByParent } = useMemo(() => splitChannelCategories(items), [items]);

  const tableData: CategoryTreeRow[] = useMemo(() => {
    if (isProvider) return items;
    return level1.map((parent) => {
      const children = childrenByParent.get(parent.id);
      return children && children.length > 0 ? { ...parent, children } : parent;
    });
  }, [isProvider, items, level1, childrenByParent]);

  const fetchItems = async () => {
    setLoading(true);
    try {
      const resp = await (request.get(apiBase) as any);
      const list: ChannelCategory[] = Array.isArray(resp) ? resp : (resp?.data || []);
      setItems(list);
      if (!isProvider) {
        const { level1: l1, childrenByParent: cmap } = splitChannelCategories(list);
        setExpandedRowKeys(l1.filter(p => (cmap.get(p.id)?.length ?? 0) > 0).map(p => p.id));
      }
    } catch (e) {
      console.error(e);
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    if (visible) {
      fetchItems();
    }
  }, [visible, apiBase]);

  const handleAdd = (defaultParentId?: number) => {
    setEditingItem(null);
    form.resetFields();
    if (!isProvider && defaultParentId) {
      form.setFieldsValue({ parent_id: defaultParentId });
    }
    setIsEditModalVisible(true);
  };

  const handleEdit = (item: ChannelCategory) => {
    setEditingItem(item);
    form.setFieldsValue({
      ...item,
      parent_id: item.parent_id ?? undefined,
      is_active: !!item.is_active,
    });
    setIsEditModalVisible(true);
  };

  const handleDelete = async (id: number) => {
    try {
      await request.delete(`${apiBase}/${id}`);
      message.success(t('common.success'));
      await fetchItems();
      onUpdate();
    } catch (e) {
      console.error(e);
    }
  };

  const handleSave = async (values: any) => {
    try {
      const payload = {
        ...values,
        parent_id: isProvider ? undefined : (values.parent_id || null),
        is_active: values.is_active ? 1 : 0,
      };
      if (editingItem) {
        await request.put(`${apiBase}/${editingItem.id}`, payload);
      } else {
        await request.post(apiBase, payload);
      }
      message.success(t('common.success'));
      setIsEditModalVisible(false);
      await fetchItems();
      onUpdate();
    } catch (e) {
      console.error(e);
    }
  };

  const editingHasChildren = Boolean(
    !isProvider && editingItem && (childrenByParent.get(editingItem.id)?.length ?? 0) > 0,
  );

  const columns = [
    {
      title: t('common.name'),
      dataIndex: 'name',
      key: 'name',
      sorter: (a: ChannelCategory, b: ChannelCategory) => (a.name || '').localeCompare(b.name || '', 'zh'),
      render: (_: any, record: ChannelCategory) => (
        <Space size={6}>
          <span>{isEn && record.name_en ? record.name_en : record.name}</span>
          {!isProvider && record.parent_id ? (
            <Tag style={{ margin: 0, fontSize: 11 }}>{t('channels.sub_category_tag', '二级')}</Tag>
          ) : null}
          {record.is_system === 1 && <Tag color="blue" style={{ margin: 0 }}>{t('channels.system_tag', '系统')}</Tag>}
        </Space>
      ),
    },
    {
      title: t('models.sort_order', '排序'),
      dataIndex: 'sort_order',
      key: 'sort_order',
      width: 90,
      sorter: (a: ChannelCategory, b: ChannelCategory) => (a.sort_order || 0) - (b.sort_order || 0),
    },
    {
      title: t('common.status'),
      dataIndex: 'is_active',
      key: 'is_active',
      width: 90,
      sorter: (a: ChannelCategory, b: ChannelCategory) => (Number(a.is_active || 0)) - (Number(b.is_active || 0)),
      render: (active: number | boolean) => (
        <Switch checked={!!active} disabled />
      ),
    },
    {
      title: t('common.actions'),
      key: 'actions',
      render: (_: any, record: ChannelCategory) => {
        const hasChildren = !isProvider && (childrenByParent.get(record.id)?.length ?? 0) > 0;
        const deleteDisabled = !isProvider && (record.is_system === 1 || hasChildren);
        return (
          <Space size={4}>
            {!isProvider && !record.parent_id && (
              <Tooltip title={t('channels.add_sub_category', '添加二级分类')}>
                <Button icon={<PlusOutlined />} onClick={() => handleAdd(record.id)} size="small" />
              </Tooltip>
            )}
            <Button icon={<EditOutlined />} onClick={() => handleEdit(record)} size="small" />
            <Popconfirm
              title={t('common.confirm_delete')}
              onConfirm={() => handleDelete(record.id)}
              disabled={deleteDisabled}
            >
              <Tooltip title={hasChildren ? t('channels.delete_sub_categories_first', '请先删除下属二级分类') : undefined}>
                <Button icon={<DeleteOutlined />} danger size="small" disabled={deleteDisabled} />
              </Tooltip>
            </Popconfirm>
          </Space>
        );
      },
      width: isProvider ? 110 : 140,
    },
  ];

  return (
    <>
      <Modal
        title={isProvider ? t('channels.manage_providers', '管理服务商') : t('channels.manage_categories', '管理渠道分类')}
        open={visible}
        onCancel={onClose}
        footer={[
          <Button key="close" onClick={onClose}>{t('common.close')}</Button>
        ]}
        width={640}
      >
        <div style={{ marginBottom: 16 }}>
          <Button type="primary" icon={<PlusOutlined />} onClick={() => handleAdd()}>
            {t('common.add')}
          </Button>
        </div>
        <Table
          dataSource={tableData}
          columns={columns}
          rowKey="id"
          loading={loading}
          pagination={false}
          size="small"
          expandable={isProvider ? undefined : {
            expandedRowKeys,
            onExpandedRowsChange: (keys) => setExpandedRowKeys(keys as number[]),
          }}
        />
      </Modal>

      <Modal
        title={editingItem ? t('common.edit') : t('common.add')}
        open={isEditModalVisible}
        onCancel={() => setIsEditModalVisible(false)}
        onOk={() => form.submit()}
      >
        <Form form={form} layout="vertical" onFinish={handleSave} initialValues={{ sort_order: 0, is_active: true }}>
          {!isProvider && (
            <Form.Item
              name="parent_id"
              label={t('channels.parent_category', '所属一级分类')}
              extra={
                editingItem?.is_system === 1
                  ? t('channels.system_category_level1_only', '系统内置一级分类不可设为二级分类')
                  : editingHasChildren
                    ? t('channels.has_children_level1_only', '该分类下存在二级分类，无法设为其他分类的子分类')
                    : undefined
              }
            >
              <Select
                allowClear
                placeholder={t('channels.parent_category_placeholder', '不选则作为一级分类')}
                disabled={Boolean(editingItem && (editingItem.is_system === 1 || editingHasChildren))}
                options={level1
                  .filter(c => c.id !== editingItem?.id)
                  .map(c => ({
                    label: isEn && c.name_en ? c.name_en : c.name,
                    value: c.id,
                  }))}
              />
            </Form.Item>
          )}
          <Form.Item name="name" label={t('common.name')} rules={[{ required: true }]}>
            <Input placeholder={isProvider ? t('channels.provider_name_placeholder', '例如：openai / custom') : t('channels.category_name_placeholder', '例如：图片')} disabled={!isProvider && editingItem?.is_system === 1} />
          </Form.Item>
          <Form.Item name="name_en" label={t('common.name_en', '英文名称')}>
            <Input placeholder={isProvider ? t('channels.provider_name_en_placeholder', '例如：OpenAI') : t('channels.category_name_en_placeholder', '例如：Image')} />
          </Form.Item>
          <Form.Item name="sort_order" label={t('models.sort_order', '排序')}>
            <InputNumber style={{ width: '100%' }} />
          </Form.Item>
          <Form.Item name="is_active" label={t('common.status')} valuePropName="checked">
            <Switch />
          </Form.Item>
        </Form>
      </Modal>
    </>
  );
};

export default ChannelCategoryManager;

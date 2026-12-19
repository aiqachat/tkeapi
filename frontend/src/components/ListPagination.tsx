/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useCallback, useState } from 'react';
import { Pagination } from 'antd';
import type { PaginationProps } from 'antd';
import i18n from '../i18n';

const LIST_DEFAULT_PAGE_SIZE = 20;
/** 与后端 `MAX_LOG_PAGE_OFFSET = 20_000` 对齐，防止百万级日志表点击末页触发深 OFFSET 慢查询 */
const LOG_PAGINATION_MAX_ITEMS = 20_000;

/** Table / List 共用分页配置（改条数、跳页、共 N 条） */
export function listPagination(overrides?: PaginationProps): PaginationProps {
  return {
    showSizeChanger: true,
    showQuickJumper: true,
    defaultPageSize: LIST_DEFAULT_PAGE_SIZE,
    pageSizeOptions: ['10', '20', '50', '100'],
    showTotal: (total) => i18n.t('common.total_records', { total }),
    ...overrides,
  };
}

/** 日志大表专用分页配置：真实展示总条数，但将可翻阅范围封顶在前 20,000 条以内 */
export function logListPagination(overrides: PaginationProps): PaginationProps {
  const rawTotal = overrides.total ?? 0;
  if (rawTotal <= LOG_PAGINATION_MAX_ITEMS) return listPagination(overrides);
  const isZh = (i18n.language || 'zh').toLowerCase().startsWith('zh');
  return listPagination({
    ...overrides,
    total: LOG_PAGINATION_MAX_ITEMS,
    showTotal: () =>
      `${i18n.t('common.total_records', { total: rawTotal })}${isZh ? '（在线仅支持翻阅前 20,000 条）' : ' (browsable up to 20,000)'}`,
  });
}

/** 页码 / 每页条数；`onChange` 可直接交给 `listPagination` / `ListPagination` */
export function useListPager(initialPageSize?: number) {
  const [page, setPage] = useState(1);
  const [pageSize, setPageSize] = useState(initialPageSize ?? LIST_DEFAULT_PAGE_SIZE);
  const onChange = useCallback((p: number, s: number) => {
    setPage(p);
    setPageSize(s);
  }, []);
  return { page, pageSize, setPage, setPageSize, onChange };
}

/** 卡片网格等非 Table 场景 */
const ListPagination: React.FC<PaginationProps> = (props) => (
  <Pagination {...listPagination(props)} />
);

export default ListPagination;

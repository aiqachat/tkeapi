/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia 
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React from 'react';
import { Alert, Typography } from 'antd';
import { useTranslation } from 'react-i18next';

const { Paragraph, Text } = Typography;

type Props = {
  provider?: 'tencent' | 'volcengine';
  title?: string;
  style?: React.CSSProperties;
};

/** 「消息通知 → 短信」余额模板推荐正文 */
const LowBalanceSmsHint: React.FC<Props> = ({
  provider = 'tencent',
  title,
  style,
}) => {
  const { t } = useTranslation();
  const body = t('admin_sms.low_balance_body', '您的额度已低于设定提醒额度');
  const tip =
    provider === 'volcengine'
      ? t('admin_sms.volcengine_tip', '火山引擎申请：正文勿写签名；无需模板变量。审核通过后填入「余额提醒模板 ID」。')
      : t('admin_sms.tencent_tip', '腾讯云申请：类型选「通知」；正文勿写签名；无需模板变量。审核通过后填入「余额提醒模板 ID」。');
  const vendor =
    provider === 'volcengine'
      ? t('settings.sms_provider_volcengine', '火山引擎')
      : t('settings.sms_provider_tencent', '腾讯云');
  return (
    <Alert
      type="info"
      showIcon
      style={style}
      message={title || t('admin_sms.low_balance_title', '{{vendor}}余额提醒短信模板（可复制申请）', { vendor })}
      description={
        <div>
          <Paragraph
            copyable={{ text: body, tooltips: [t('common.copy', '复制'), t('common.copied', '已复制')] }}
            style={{
              marginBottom: 6,
              fontFamily: 'ui-monospace, SFMono-Regular, Menlo, monospace',
              fontSize: 13,
            }}
          >
            {body}
          </Paragraph>
          <Text type="secondary" style={{ fontSize: 12 }}>
            {tip}
          </Text>
        </div>
      }
    />
  );
};

export default LowBalanceSmsHint;

import { Typography } from 'antd';
import { useTranslation } from 'react-i18next';

export interface MountedModelRule {
  name: string;
  eid?: string;
}

export default function ModelIdCell({ modelId, rules, alias }: {
  modelId: string;
  rules?: MountedModelRule[];
  alias?: string;
}) {
  const { t } = useTranslation();
  return (
    <div className="flex w-full min-w-0 flex-col gap-0.5 whitespace-normal">
      <div className="break-all">
        <Typography.Text className="monochrome-copy" copyable={{ text: modelId }} style={{ fontSize: 13, lineHeight: 1.2 }}>
          <span className="model-id-value" title={modelId}>{modelId}</span>
        </Typography.Text>
      </div>
      {rules?.map((rule, index) => (
        <div key={index} className="model-id-rule flex min-w-0 flex-col gap-0.5 text-[11px] leading-tight text-muted-foreground">
          <div className="flex items-center gap-1">
            <span className="shrink-0">{t('models.mounted_prefix')}</span>
            <span className="truncate" title={rule.name}>{rule.name}</span>
          </div>
          {rule.eid && <div className="model-id-eid">EID: <span className="font-mono">{rule.eid}</span></div>}
        </div>
      ))}
      {alias && <div className="break-all text-[11px] leading-tight text-muted-foreground">
        {t('models.alias_prefix')} <span className="font-mono">{alias}</span>
      </div>}
    </div>
  );
}

import SmartSvgIcon from '../SmartSvgIcon';

export default function ModelListLogo({ logo, fallbackName }: { logo?: string | null; fallbackName?: string }) {
  if (logo) {
    return (
      <div style={{
        width: 32, height: 32, borderRadius: 8,
        background: 'rgba(128,128,128,0.05)',
        display: 'flex', alignItems: 'center', justifyContent: 'center',
        border: '1px solid rgba(128,128,128,0.15)',
        flexShrink: 0
      }}>
        <SmartSvgIcon
          src={`/assets/icons/lobe/${logo}.svg`}
          alt=""
          style={{ width: 20, height: 20, objectFit: 'contain' }}
          onError={e => { (e.target as HTMLImageElement).style.display = 'none'; }}
        />
      </div>
    );
  }
  return (
    <div style={{
      width: 32, height: 32, borderRadius: 8,
      background: 'rgba(128,128,128,0.04)',
      display: 'flex', alignItems: 'center', justifyContent: 'center',
      border: '1px dashed rgba(128,128,128,0.2)',
      color: 'var(--text-secondary, #8c8c8c)',
      flexShrink: 0,
      fontSize: 14,
      fontWeight: 'bold',
      textTransform: 'uppercase'
    }}>
      {(fallbackName || 'M').charAt(0)}
    </div>
  );
}

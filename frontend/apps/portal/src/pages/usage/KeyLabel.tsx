interface KeyLabelProps {
  item: {
    key_name?: string | null;
    key_prefix?: string | null;
    key_deleted?: boolean;
  };
}

export function KeyLabel({ item }: KeyLabelProps) {
  const label = item.key_name || item.key_prefix || '—';
  const deleted = Boolean(item.key_deleted) && label !== '—';
  return (
    <span
      className={deleted ? 'mf-key-deleted' : undefined}
      title={deleted ? '该 Key 已删除' : label}
    >
      {label}
    </span>
  );
}

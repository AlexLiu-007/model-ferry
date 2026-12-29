export interface UsageDroppedFieldsProps {
  fields: string[];
}

export function UsageDroppedFields({ fields }: UsageDroppedFieldsProps) {
  const unique = Array.from(
    new Set(fields.map((field) => field.trim()).filter(Boolean))
  );
  if (unique.length === 0) {
    return null;
  }
  return (
    <span
      className="usage-dropped-fields"
      title="目标协议不支持，协议转换时已忽略"
    >
      {unique.map((field) => (
        <code key={field} className="usage-dropped-fields__chip">
          {field}
        </code>
      ))}
    </span>
  );
}

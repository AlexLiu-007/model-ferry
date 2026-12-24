type QueryValue = string | number | undefined | null;

export const buildQuery = (entries: Array<[string, QueryValue]>): string => {
  const query = new URLSearchParams();
  for (const [key, value] of entries) {
    if (value === undefined || value === null || value === '') {
      continue;
    }
    query.set(key, String(value));
  }
  const serialized = query.toString();
  return serialized ? `?${serialized}` : '';
};

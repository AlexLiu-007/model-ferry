import { Button, Tooltip } from 'antd';
import { useCallback, useEffect, useRef, useState, type ReactNode } from 'react';

export interface CopyResult {
  ok: boolean;
  error?: string;
}

const legacyCopy = (text: string): boolean => {
  if (typeof document === 'undefined') {
    return false;
  }
  const textarea = document.createElement('textarea');
  textarea.value = text;
  textarea.setAttribute('readonly', '');
  textarea.style.position = 'fixed';
  textarea.style.opacity = '0';
  document.body.appendChild(textarea);
  textarea.select();
  let ok = false;
  try {
    ok = document.execCommand('copy');
  } catch {
    ok = false;
  }
  textarea.remove();
  return ok;
};

export const copyText = async (text: string): Promise<CopyResult> => {
  if (navigator.clipboard?.writeText) {
    try {
      await navigator.clipboard.writeText(text);
      return { ok: true };
    } catch {
      return legacyCopy(text)
        ? { ok: true }
        : { ok: false, error: '剪贴板权限被拒绝，请手动复制' };
    }
  }
  return legacyCopy(text)
    ? { ok: true }
    : { ok: false, error: '当前环境不支持自动复制，请手动复制' };
};

export interface UseCopyToClipboardOptions {
  resetMs?: number;
  onResult?: (result: CopyResult) => void;
}

export const useCopyToClipboard = (
  options: UseCopyToClipboardOptions = {}
) => {
  const [copied, setCopied] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const timerRef = useRef<number | null>(null);

  useEffect(
    () => () => {
      if (timerRef.current !== null) {
        window.clearTimeout(timerRef.current);
      }
    },
    []
  );

  const copy = useCallback(
    async (value: string): Promise<CopyResult> => {
      const result = await copyText(value);
      setCopied(result.ok);
      setError(result.ok ? null : (result.error ?? '复制失败，请手动复制'));
      options.onResult?.(result);
      if (timerRef.current !== null) {
        window.clearTimeout(timerRef.current);
      }
      if (result.ok) {
        timerRef.current = window.setTimeout(() => {
          setCopied(false);
        }, options.resetMs ?? 2000);
      }
      return result;
    },
    [options]
  );

  return { copy, copied, error };
};

export interface CopyButtonProps {
  value: string;
  ariaLabel?: string;
  children?: ReactNode;
  size?: 'small' | 'middle' | 'large';
  type?: 'text' | 'default' | 'primary' | 'dashed' | 'link';
  onResult?: (result: CopyResult) => void;
}

export function CopyButton({
  value,
  ariaLabel = '复制',
  children,
  size = 'small',
  type = 'text',
  onResult
}: CopyButtonProps) {
  const { copy, copied, error } = useCopyToClipboard({ onResult });
  const label = copied ? '已复制' : error ? '复制失败' : (children ?? '复制');
  return (
    <Tooltip title={error ?? ariaLabel}>
      <Button
        size={size}
        type={type}
        aria-label={ariaLabel}
        onClick={(event) => {
          event.stopPropagation();
          void copy(value);
        }}
      >
        {label}
      </Button>
    </Tooltip>
  );
}

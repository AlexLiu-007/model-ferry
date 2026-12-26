export const DEFAULT_PROTOCOL = 'openai_chat';

export const PROTOCOL_OPTIONS: { label: string; value: string }[] = [
  { label: 'OpenAI Chat', value: 'openai_chat' },
  { label: 'OpenAI Responses', value: 'openai_responses' },
  { label: 'OpenAI Realtime', value: 'openai_realtime' },
  { label: 'OpenAI Images', value: 'openai_images' },
  { label: 'OpenAI Audio', value: 'openai_audio' },
  { label: 'Anthropic Messages', value: 'anthropic_messages' },
  { label: 'Gemini generateContent', value: 'gemini_generate_content' },
  { label: 'AWS Bedrock Converse', value: 'bedrock_converse' },
  { label: 'DeepSeek Chat', value: 'deepseek_chat' },
  { label: 'Kimi Chat', value: 'moonshot_chat' },
  { label: 'Kimi Messages', value: 'moonshot_messages' },
  { label: 'Qwen DashScope', value: 'dashscope_chat' },
  { label: '火山方舟 Chat', value: 'ark_chat' },
  { label: 'Seedream 图片', value: 'ark_images' },
  { label: '视频', value: 'ark_video' },
  { label: '智谱 GLM', value: 'zhipu_chat' },
  { label: 'MiniMax Chat', value: 'minimax_chat' },
  { label: 'MiniMax Messages', value: 'minimax_messages' },
  { label: 'OpenRouter', value: 'openrouter_chat' },
  { label: 'xAI Grok', value: 'xai_chat' }
];

export const STANDARD_MAPPING_PROTOCOL_OPTIONS: { label: string; value: string }[] = [
  { label: 'OpenAI Chat', value: 'openai_chat' },
  { label: 'OpenAI Responses', value: 'openai_responses' },
  { label: 'Anthropic Messages', value: 'anthropic_messages' },
  { label: 'Gemini generateContent', value: 'gemini_generate_content' },
  { label: 'AWS Bedrock Converse', value: 'bedrock_converse' },
  { label: 'OpenAI Images', value: 'openai_images' },
  { label: 'OpenAI Audio', value: 'openai_audio' }
];

export const PROTOCOL_LABELS: Record<string, string> = Object.fromEntries(
  PROTOCOL_OPTIONS.map((option) => [option.value, option.label])
);

export const protocolLabel = (code: string): string =>
  PROTOCOL_LABELS[code] ?? code;

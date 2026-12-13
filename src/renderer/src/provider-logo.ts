import type { Provider } from '../../shared'

export function configuredProviderLogoId(provider: Provider) {
  const clue = `${provider.catalogId || ""} ${provider.kind} ${provider.name} ${provider.endpoint}`.toLowerCase(),
    aliases: Array<[RegExp, string]> = [
      [/openrouter/, "openrouter"],
      [/deepseek/, "deepseek"],
      [/volcengine|volces\.com|ark\.cn-beijing/, "volcengine"],
      [/anthropic|claude/, "anthropic"],
      [/google|gemini|generativelanguage/, "google"],
      [/(?:^|\s)xai(?:\s|$)|grok|api\.x\.ai/, "xai"],
      [/zhipu|bigmodel|z\.ai|(?:^|\s)zai(?:-|\s|$)/, "zai"],
      [/moonshot|kimi/, "moonshotai"],
      [/xiaomi|mimo/, "xiaomi"],
      [/minimax/, "minimax"],
      [/(?:^|\s)groq(?:\s|$)|api\.groq/, "groq"],
      [/nvidia|integrate\.api\.nvidia/, "nvidia"],
      [/bedrock/, "amazon-bedrock"],
      [/azure/, "azure"],
      [/ollama/, "ollama"],
      [/lmstudio|lm studio/, "lmstudio"],
      [/llamacpp|llama\.cpp/, "llamacpp"],
      [/(?:^|\s)vllm(?:\s|$)/, "vllm"],
      [/openai|api\.openai\.com/, "openai"],
    ];
  return aliases.find(([pattern]) => pattern.test(clue))?.[1];
}

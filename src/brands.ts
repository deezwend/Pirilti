import deepseek from '@lobehub/icons-static-svg/icons/deepseek-color.svg'
import qwen from '@lobehub/icons-static-svg/icons/qwen-color.svg'
import meta from '@lobehub/icons-static-svg/icons/meta-color.svg'
import mistral from '@lobehub/icons-static-svg/icons/mistral-color.svg'
import gemma from '@lobehub/icons-static-svg/icons/gemma-color.svg'
import gemini from '@lobehub/icons-static-svg/icons/gemini-color.svg'
import claude from '@lobehub/icons-static-svg/icons/claude-color.svg'
import openai from '@lobehub/icons-static-svg/icons/openai.svg'
import grok from '@lobehub/icons-static-svg/icons/grok.svg'
import xai from '@lobehub/icons-static-svg/icons/xai.svg'
import kimi from '@lobehub/icons-static-svg/icons/kimi-color.svg'
import zhipu from '@lobehub/icons-static-svg/icons/zhipu-color.svg'
import minimax from '@lobehub/icons-static-svg/icons/minimax-color.svg'
import cohere from '@lobehub/icons-static-svg/icons/cohere-color.svg'
import microsoft from '@lobehub/icons-static-svg/icons/microsoft-color.svg'
import yi from '@lobehub/icons-static-svg/icons/yi-color.svg'
import nvidia from '@lobehub/icons-static-svg/icons/nvidia-color.svg'
import nousresearch from '@lobehub/icons-static-svg/icons/nousresearch.svg'
import perplexity from '@lobehub/icons-static-svg/icons/perplexity-color.svg'
import stepfun from '@lobehub/icons-static-svg/icons/stepfun-color.svg'
import baichuan from '@lobehub/icons-static-svg/icons/baichuan-color.svg'
import hunyuan from '@lobehub/icons-static-svg/icons/hunyuan-color.svg'
import doubao from '@lobehub/icons-static-svg/icons/doubao-color.svg'
import baidu from '@lobehub/icons-static-svg/icons/baidu-color.svg'
import ibm from '@lobehub/icons-static-svg/icons/ibm.svg'
import ai21 from '@lobehub/icons-static-svg/icons/ai21.svg'
import arcee from '@lobehub/icons-static-svg/icons/arcee-color.svg'
import reka from '@lobehub/icons-static-svg/icons/reka.svg'
import upstage from '@lobehub/icons-static-svg/icons/upstage-color.svg'
import internlm from '@lobehub/icons-static-svg/icons/internlm-color.svg'
import ling from '@lobehub/icons-static-svg/icons/ling-color.svg'
import longcat from '@lobehub/icons-static-svg/icons/longcat-color.svg'
import xiaomimimo from '@lobehub/icons-static-svg/icons/xiaomimimo.svg'
import spark from '@lobehub/icons-static-svg/icons/spark-color.svg'
import sensenova from '@lobehub/icons-static-svg/icons/sensenova-color.svg'

// Model families -> icon. Keys are also used as data-provider so the theme
// filters in style.css can invert monochrome logos.
export const modelIcons: Record<string, string> = {
  deepseek, qwen, meta, mistral, gemma, gemini, claude, openai, grok, xai,
  kimi, zhipu, minimax, cohere, microsoft, yi, nvidia, nousresearch,
  perplexity, stepfun, baichuan, hunyuan, doubao, baidu, ibm, ai21, arcee,
  reka, upstage, internlm, ling, longcat, xiaomimimo, spark, sensenova,
}

const edge = (body: string) => new RegExp('(?:^|[^a-z0-9])(?:' + body + ')(?:$|[^a-z0-9])')

// Order matters: more specific families (e.g. nemotron) must win over the
// base family they are built on (llama).
const families: [RegExp, string][] = [
  [/deepseek/, 'deepseek'],
  [/(?:^|[^a-z0-9])(?:qwen|qwq)/, 'qwen'],
  [edge('kimi|moonshot|moonshotai'), 'kimi'],
  [edge('glm|chatglm|zhipu|zai|z-ai'), 'zhipu'],
  [/minimax/, 'minimax'],
  [/nemotron|nvidia/, 'nvidia'],
  [/hermes|nous/, 'nousresearch'],
  [/claude|anthropic/, 'claude'],
  [/gemma/, 'gemma'],
  [/gemini/, 'gemini'],
  [edge('grok'), 'grok'],
  [edge('xai|x-ai'), 'xai'],
  [/gpt|chatgpt|openai|codex|davinci/, 'openai'],
  [edge('o1|o3|o4'), 'openai'],
  [/llama/, 'meta'],
  [/mistral|mixtral|codestral|ministral|magistral|devstral|pixtral/, 'mistral'],
  [edge('phi(?:-?\\d|-)'), 'microsoft'],
  [edge('yi'), 'yi'],
  [/cohere|command-[ar]/, 'cohere'],
  [/perplexity|sonar/, 'perplexity'],
  [/hunyuan|tencent/, 'hunyuan'],
  [/doubao|bytedance|seed-?[a-z0-9]/, 'doubao'],
  [/ernie|baidu/, 'baidu'],
  [/stepfun|step-[a-z0-9]/, 'stepfun'],
  [/baichuan/, 'baichuan'],
  [/granite|ibm/, 'ibm'],
  [/jamba|ai21/, 'ai21'],
  [/arcee/, 'arcee'],
  [/reka/, 'reka'],
  [/upstage|solar-/, 'upstage'],
  [/internlm/, 'internlm'],
  [edge('ling'), 'ling'],
  [/longcat/, 'longcat'],
  [/mimo/, 'xiaomimimo'],
  [edge('spark'), 'spark'],
  [/sensenova/, 'sensenova'],
]

// Resolve a model ID/label to a brand key, e.g. "accounts/fireworks/models/deepseek-v3" -> "deepseek".
export function modelBrand(...parts: (string | null | undefined)[]){
  const text = parts.filter(Boolean).join(' ').toLowerCase()
  if(!text)return
  for(const [pattern, brand] of families) if(pattern.test(text)) return brand
}

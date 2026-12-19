import React from 'react';

interface Token {
  text: string;
  className?: string;
}

const HTTP_METHODS: Record<string, string> = {
  GET: 'hl-method-get',
  HEAD: 'hl-method-get',
  OPTIONS: 'hl-method-get',
  POST: 'hl-method-post',
  PUT: 'hl-method-put',
  PATCH: 'hl-method-put',
  DELETE: 'hl-method-delete',
};

const SHELL_KEYWORDS = new Set([
  'if', 'then', 'else', 'elif', 'fi', 'for', 'in', 'do', 'done',
  'while', 'until', 'case', 'esac', 'function', 'return', 'local',
]);

const SHELL_COMMANDS = new Set([
  'curl', 'wget', 'export', 'unset', 'source', 'alias',
  'npm', 'npx', 'pnpm', 'yarn', 'bun', 'uv', 'pip', 'pip3',
  'python', 'python3', 'node', 'tsx', 'deno',
  'claude', 'codex', 'git', 'docker', 'sudo', 'brew',
  'echo', 'printf', 'cat', 'jq', 'sed', 'awk', 'grep', 'rg',
  'cd', 'pwd', 'ls', 'mkdir', 'cp', 'mv', 'rm', 'chmod', 'touch',
]);

function pushToken(tokens: Token[], text: string, className?: string) {
  if (!text) return;
  const last = tokens[tokens.length - 1];
  if (last && last.className === className) {
    last.text += text;
  } else {
    tokens.push({ text, className });
  }
}

/** 扫描并高亮 JSON / JSONC 片段（区分 key 与 string、软化标点、突出数值与布尔值） */
function tokenizeJson(code: string): Token[] {
  const tokens: Token[] = [];
  let i = 0;
  const len = code.length;

  while (i < len) {
    const ch = code[i];

    // 空白保持原样
    if (/\s/.test(ch)) {
      let j = i + 1;
      while (j < len && /\s/.test(code[j])) j++;
      pushToken(tokens, code.slice(i, j));
      i = j;
      continue;
    }

    // 单行注释 (JSONC)
    if (ch === '/' && code[i + 1] === '/') {
      const nl = code.indexOf('\n', i);
      const end = nl === -1 ? len : nl;
      pushToken(tokens, code.slice(i, end), 'hl-comment');
      i = end;
      continue;
    }

    // 块注释 (JSONC)
    if (ch === '/' && code[i + 1] === '*') {
      const close = code.indexOf('*/', i + 2);
      const end = close === -1 ? len : close + 2;
      pushToken(tokens, code.slice(i, end), 'hl-comment');
      i = end;
      continue;
    }

    // 字符串或键名
    if (ch === '"') {
      let j = i + 1;
      while (j < len) {
        if (code[j] === '\\') {
          j += 2;
          continue;
        }
        if (code[j] === '"') {
          j++;
          break;
        }
        j++;
      }
      let k = j;
      while (k < len && (code[k] === ' ' || code[k] === '\t')) k++;
      const isKey = code[k] === ':';
      pushToken(tokens, code.slice(i, j), isKey ? 'hl-key' : 'hl-string');
      i = j;
      continue;
    }

    // 数字
    if (ch === '-' || (ch >= '0' && ch <= '9')) {
      const numMatch = code.slice(i).match(/^-?\d+(?:\.\d+)?(?:[eE][+-]?\d+)?/);
      if (numMatch) {
        pushToken(tokens, numMatch[0], 'hl-number');
        i += numMatch[0].length;
        continue;
      }
    }

    // 布尔 / null
    if (ch === 't' || ch === 'f' || ch === 'n') {
      const litMatch = code.slice(i).match(/^(true|false|null)(?![A-Za-z0-9_])/);
      if (litMatch) {
        pushToken(tokens, litMatch[0], litMatch[0] === 'null' ? 'hl-null' : 'hl-boolean');
        i += litMatch[0].length;
        continue;
      }
    }

    // 结构标点
    if ('{}[]:,'.includes(ch)) {
      pushToken(tokens, ch, 'hl-punct');
      i++;
      continue;
    }

    pushToken(tokens, ch);
    i++;
  }

  return tokens;
}

/** 渲染带 $VAR 插值的双引号文本 */
function tokenizeInterpolatedString(tokens: Token[], text: string, baseClass: string) {
  let i = 0;
  const len = text.length;
  while (i < len) {
    const dollar = text.indexOf('$', i);
    if (dollar === -1) {
      pushToken(tokens, text.slice(i), baseClass);
      break;
    }
    if (dollar > i) {
      pushToken(tokens, text.slice(i, dollar), baseClass);
    }
    const varMatch = text.slice(dollar).match(/^\$(?:\{[A-Za-z_][A-Za-z0-9_]*\}|[A-Za-z_][A-Za-z0-9_]*)/);
    if (varMatch) {
      pushToken(tokens, varMatch[0], 'hl-var');
      i = dollar + varMatch[0].length;
    } else {
      pushToken(tokens, '$', baseClass);
      i = dollar + 1;
    }
  }
}

/** 扫描并高亮 Bash / Shell / cURL 命令（支持 -X METHOD、URL、HTTP Header 与内嵌 -d '{...}' JSON） */
function tokenizeBash(code: string): Token[] {
  const tokens: Token[] = [];
  let i = 0;
  const len = code.length;
  let expectCommand = true;
  let expectMethod = false;
  let lastNonWsWasLineCont = false;

  while (i < len) {
    const ch = code[i];

    // 空白与换行
    if (/\s/.test(ch)) {
      let j = i + 1;
      while (j < len && /\s/.test(code[j])) j++;
      const ws = code.slice(i, j);
      pushToken(tokens, ws);
      if (ws.includes('\n') && !lastNonWsWasLineCont) {
        expectCommand = true;
        expectMethod = false;
      }
      lastNonWsWasLineCont = false;
      i = j;
      continue;
    }

    // 行注释
    if (ch === '#') {
      const nl = code.indexOf('\n', i);
      const end = nl === -1 ? len : nl;
      pushToken(tokens, code.slice(i, end), 'hl-comment');
      lastNonWsWasLineCont = false;
      i = end;
      continue;
    }

    // 续行符 \
    if (ch === '\\' && (code[i + 1] === '\n' || (code[i + 1] === '\r' && code[i + 2] === '\n'))) {
      pushToken(tokens, '\\', 'hl-punct');
      lastNonWsWasLineCont = true;
      i++;
      continue;
    }

    lastNonWsWasLineCont = false;

    // 单引号字符串：若内部为 JSON 对象/数组则递归使用 JSON 高亮
    if (ch === "'") {
      const close = code.indexOf("'", i + 1);
      const end = close === -1 ? len : close + 1;
      const inner = close === -1 ? code.slice(i + 1) : code.slice(i + 1, close);
      const trimmed = inner.trim();
      const looksLikeJson =
        (trimmed.startsWith('{') && trimmed.endsWith('}')) ||
        (trimmed.startsWith('[') && trimmed.endsWith(']'));

      if (looksLikeJson) {
        pushToken(tokens, "'", 'hl-punct');
        tokens.push(...tokenizeJson(inner));
        if (close !== -1) pushToken(tokens, "'", 'hl-punct');
      } else {
        pushToken(tokens, code.slice(i, end), 'hl-string');
      }
      i = end;
      expectCommand = false;
      expectMethod = false;
      continue;
    }

    // 双引号字符串：识别 HTTP Header、URL 及 $VAR 插值
    if (ch === '"') {
      let j = i + 1;
      while (j < len) {
        if (code[j] === '\\') {
          j += 2;
          continue;
        }
        if (code[j] === '"') {
          j++;
          break;
        }
        j++;
      }
      const hasClose = j <= len && code[j - 1] === '"' && j > i + 1;
      const inner = hasClose ? code.slice(i + 1, j - 1) : code.slice(i + 1, j);
      const isSingleLine = !inner.includes('\n');
      const headerMatch =
        isSingleLine && !/^https?:\/\//i.test(inner)
          ? inner.match(/^([A-Za-z][A-Za-z0-9-]*)(\s*:\s*)(.*)$/)
          : null;

      if (headerMatch) {
        pushToken(tokens, '"', 'hl-punct');
        pushToken(tokens, headerMatch[1], 'hl-key');
        pushToken(tokens, headerMatch[2], 'hl-punct');
        tokenizeInterpolatedString(tokens, headerMatch[3], 'hl-string');
        if (hasClose) pushToken(tokens, '"', 'hl-punct');
      } else if (isSingleLine && /^https?:\/\//i.test(inner)) {
        pushToken(tokens, '"', 'hl-punct');
        tokenizeInterpolatedString(tokens, inner, 'hl-url');
        if (hasClose) pushToken(tokens, '"', 'hl-punct');
      } else {
        pushToken(tokens, '"', 'hl-punct');
        tokenizeInterpolatedString(tokens, inner, 'hl-string');
        if (hasClose) pushToken(tokens, '"', 'hl-punct');
      }
      i = j;
      expectCommand = false;
      expectMethod = false;
      continue;
    }

    // 环境变量 $VAR / ${VAR}
    if (ch === '$') {
      const varMatch = code.slice(i).match(/^\$(?:\{[A-Za-z_][A-Za-z0-9_]*\}|[A-Za-z_][A-Za-z0-9_]*)/);
      if (varMatch) {
        pushToken(tokens, varMatch[0], 'hl-var');
        i += varMatch[0].length;
        expectCommand = false;
        expectMethod = false;
        continue;
      }
    }

    // 管道与命令分隔符
    const opMatch = code.slice(i).match(/^(?:&&|\|\||>>|<<|[|;><])/);
    if (opMatch) {
      pushToken(tokens, opMatch[0], 'hl-punct');
      i += opMatch[0].length;
      if (opMatch[0] === '&&' || opMatch[0] === '||' || opMatch[0] === '|' || opMatch[0] === ';') {
        expectCommand = true;
        expectMethod = false;
      }
      continue;
    }

    // 其余非空白词元
    let j = i;
    while (j < len && !/[\s'"`#$|;&><]/.test(code[j])) {
      if (code[j] === '\\' && (code[j + 1] === '\n' || code[j + 1] === '\r')) break;
      j++;
    }
    const word = code.slice(i, j);
    if (!word) {
      pushToken(tokens, ch);
      i++;
      continue;
    }

    if (/^https?:\/\/\S+$/i.test(word)) {
      pushToken(tokens, word, 'hl-url');
      expectCommand = false;
      expectMethod = false;
    } else if (expectMethod && HTTP_METHODS[word.toUpperCase()]) {
      pushToken(tokens, word, HTTP_METHODS[word.toUpperCase()]);
      expectCommand = false;
      expectMethod = false;
    } else if (/^-{1,2}[A-Za-z0-9][A-Za-z0-9_-]*$/.test(word)) {
      pushToken(tokens, word, 'hl-flag');
      expectCommand = false;
      expectMethod = word === '-X' || word === '--request';
    } else if (expectCommand && /^[A-Za-z_][A-Za-z0-9_]*=/.test(word)) {
      const eqIdx = word.indexOf('=');
      pushToken(tokens, word.slice(0, eqIdx), 'hl-key');
      pushToken(tokens, '=', 'hl-punct');
      const val = word.slice(eqIdx + 1);
      if (val) pushToken(tokens, val, /^https?:\/\//i.test(val) ? 'hl-url' : 'hl-string');
      expectCommand = false;
      expectMethod = false;
    } else if (SHELL_KEYWORDS.has(word)) {
      pushToken(tokens, word, 'hl-keyword');
      expectCommand = word === 'then' || word === 'do' || word === 'else';
      expectMethod = false;
    } else if (expectCommand && SHELL_COMMANDS.has(word)) {
      pushToken(tokens, word, 'hl-cmd');
      expectCommand = false;
      expectMethod = false;
    } else if (/^\d+(?:\.\d+)?$/.test(word)) {
      pushToken(tokens, word, 'hl-number');
      expectCommand = false;
      expectMethod = false;
    } else {
      pushToken(tokens, word);
      expectCommand = false;
      expectMethod = false;
    }

    i = j;
  }

  return tokens;
}

/** 扫描并高亮 HTTP 请求/Header 片段 */
function tokenizeHttp(code: string): Token[] {
  const tokens: Token[] = [];
  const lines = code.split('\n');
  let inBody = false;

  for (let idx = 0; idx < lines.length; idx++) {
    const line = lines[idx];
    if (idx > 0) pushToken(tokens, '\n');

    if (inBody) {
      const rest = lines.slice(idx).join('\n');
      const trimmed = rest.trim();
      if (trimmed.startsWith('{') || trimmed.startsWith('[')) {
        tokens.push(...tokenizeJson(rest));
      } else {
        pushToken(tokens, rest);
      }
      break;
    }

    if (line.trim() === '') {
      inBody = true;
      pushToken(tokens, line);
      continue;
    }

    const reqMatch = line.match(/^(GET|POST|PUT|PATCH|DELETE|HEAD|OPTIONS)(\s+)(\S+)(?:\s+(HTTP\/[\d.]+))?$/);
    if (reqMatch) {
      pushToken(tokens, reqMatch[1], HTTP_METHODS[reqMatch[1]] || 'hl-keyword');
      pushToken(tokens, reqMatch[2]);
      pushToken(tokens, reqMatch[3], 'hl-url');
      if (reqMatch[4]) {
        pushToken(tokens, ' ');
        pushToken(tokens, reqMatch[4], 'hl-punct');
      }
      continue;
    }

    const headerMatch = line.match(/^([A-Za-z][A-Za-z0-9-]*)(\s*:\s*)(.*)$/);
    if (headerMatch) {
      pushToken(tokens, headerMatch[1], 'hl-key');
      pushToken(tokens, headerMatch[2], 'hl-punct');
      pushToken(tokens, headerMatch[3], 'hl-string');
      continue;
    }

    pushToken(tokens, line);
  }

  return tokens;
}

/** 对 API 文档高频语言（bash/curl、json、http）返回精调语义高亮节点；其余语言返回 null 交由 highlight.js 处理 */
export function renderEnhancedCode(language: string, code: string): React.ReactNode | null {
  const lang = language.trim().toLowerCase();
  let tokens: Token[] | null = null;

  if (lang === 'bash' || lang === 'sh' || lang === 'shell' || lang === 'zsh' || lang === 'curl') {
    tokens = tokenizeBash(code);
  } else if (lang === 'json' || lang === 'jsonc' || lang === 'json5') {
    tokens = tokenizeJson(code);
  } else if (lang === 'http' || lang === 'https') {
    tokens = tokenizeHttp(code);
  }

  if (!tokens) return null;

  return tokens.map((tok, idx) =>
    tok.className ? (
      <span key={idx} className={tok.className}>
        {tok.text}
      </span>
    ) : (
      tok.text
    ),
  );
}

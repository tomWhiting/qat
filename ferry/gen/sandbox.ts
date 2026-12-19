// Run the pinned SDK without a network, clock, entropy source or host
// environment. Modules are transpiled from the virtual file system and see
// lexical stand-ins for every ambient they could use to reach the host, so
// two runs observe the same bytes.

import { createRequire } from 'node:module';
import { posix } from 'node:path';
import vm from 'node:vm';
import type { Inputs } from './program.ts';
import { SDK_ROOT } from './program.ts';

const hostRequire = createRequire(import.meta.url);
const realSetImmediate = setImmediate;

export interface Frame {
  fn: string;
  file: string;
  line: number;
  col: number;
}

export type CapturedBody =
  | { kind: 'none' }
  | { kind: 'text'; text: string }
  | { kind: 'bytes'; hex: string }
  | { kind: 'form'; parts: { name: string; value?: string; file?: { name: string; type: string; text: string } }[] }
  | { kind: 'other'; what: string };

export interface Captured {
  method: string;
  url: string;
  /** Lower-case names in name order, as a fetch implementation would send them. */
  headers: [string, string][];
  /** Header names the fetch implementation derived from the body. */
  implied: string[];
  body: CapturedBody;
  /** Other request options the SDK passed. */
  init: string[];
  stack: Frame[];
  /** Virtual milliseconds since the sandbox started. */
  at: number;
}

export interface Canned {
  status: number;
  headers?: [string, string][];
  body?: string | Uint8Array | null;
  /** Reject the fetch promise instead, as a failed connection would. */
  fail?: string;
}

export interface Environment {
  platform: string;
  arch: string;
  node: string;
  env: Record<string, string>;
}

export interface Event {
  kind: 'env' | 'builtin' | 'stub' | 'console' | 'process' | 'global';
  detail: string;
}

export type Outcome =
  | { kind: 'value'; value: unknown }
  | { kind: 'throw'; error: unknown }
  | { kind: 'stalled' };

interface SourceMap {
  /** Per generated line: [generatedColumn, sourceLine, sourceColumn]. */
  lines: [number, number, number][][];
}

const B64 = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/';

function decodeMappings(mappings: string): SourceMap {
  const lines: [number, number, number][][] = [];
  let srcLine = 0;
  let srcCol = 0;
  for (const line of mappings.split(';')) {
    const out: [number, number, number][] = [];
    let genCol = 0;
    for (const segment of line.split(',')) {
      if (!segment) continue;
      const values: number[] = [];
      let value = 0;
      let shift = 0;
      for (const ch of segment) {
        const digit = B64.indexOf(ch);
        value |= (digit & 31) << shift;
        if (digit & 32) shift += 5;
        else {
          values.push(value & 1 ? -(value >> 1) : value >> 1);
          value = 0;
          shift = 0;
        }
      }
      genCol += values[0] ?? 0;
      if (values.length >= 4) {
        srcLine += values[2]!;
        srcCol += values[3]!;
        out.push([genCol, srcLine, srcCol]);
      }
    }
    lines.push(out);
  }
  return { lines };
}

const BUILTIN_REAL = new Set(['path', 'url', 'util', 'events', 'buffer', 'string_decoder', 'querystring', 'assert', 'stream', 'stream/web']);

export class Sandbox {
  readonly calls: Captured[] = [];
  /** A `Date` of the sandbox's own class, so `instanceof Date` holds inside it. */
  makeDate: (text: string) => Date = (text) => new Date(text);
  readonly events: Event[] = [];
  responder: (call: Captured, index: number) => Canned = () => ({ status: 200, headers: [['content-type', 'application/json']], body: '{}' });

  private readonly inputs: Inputs;
  private readonly environment: Environment;
  private readonly modules = new Map<string, { exports: unknown }>();
  private readonly maps = new Map<string, SourceMap>();
  private readonly compilerOptions: Record<string, unknown>;
  private readonly paths: [RegExp, string[]][] = [];
  private readonly shadows: Record<string, unknown>;
  private readonly shadowNames: string[];
  private readonly seenEvents = new Set<string>();
  private now = 0;
  private timerSeq = 0;
  private timers = new Map<number, { at: number; fn: () => void; every?: number }>();
  private random = 0x2545f491;
  private uuid = 0;

  constructor(inputs: Inputs, compilerOptions: Record<string, unknown>, environment: Environment) {
    this.inputs = inputs;
    this.environment = environment;
    const ts = inputs.ts;
    this.compilerOptions = {
      target: compilerOptions['target'] ?? ts.ScriptTarget.ES2022,
      useDefineForClassFields: compilerOptions['useDefineForClassFields'],
      experimentalDecorators: compilerOptions['experimentalDecorators'],
      jsx: compilerOptions['jsx'] ?? ts.JsxEmit.React,
      module: ts.ModuleKind.CommonJS,
      esModuleInterop: true,
      sourceMap: true,
      allowJs: true,
    };
    const paths = (compilerOptions['paths'] ?? {}) as Record<string, string[]>;
    for (const pattern of Object.keys(paths)) {
      const source = pattern.replace(/[.+?^${}()|[\]\\]/g, '\\$&').replace('*', '(.*)');
      this.paths.push([new RegExp(`^${source}$`), paths[pattern]!]);
    }
    this.shadows = this.makeShadows();
    this.shadowNames = Object.keys(this.shadows);
  }

  note(kind: Event['kind'], detail: string): void {
    const key = `${kind}:${detail}`;
    if (this.seenEvents.has(key)) return;
    this.seenEvents.add(key);
    this.events.push({ kind, detail });
  }

  // ---- ambient stand-ins ----------------------------------------------

  private makeShadows(): Record<string, unknown> {
    const self = this;
    const env = new Proxy(
      {},
      {
        get: (_t, key) => {
          if (typeof key !== 'string') return undefined;
          self.note('env', key);
          return self.environment.env[key];
        },
        has: (_t, key) => typeof key === 'string' && key in self.environment.env,
        ownKeys: () => Object.keys(self.environment.env),
        getOwnPropertyDescriptor: (_t, key) =>
          typeof key === 'string' && key in self.environment.env
            ? { value: self.environment.env[key], enumerable: true, configurable: true }
            : undefined,
      },
    );
    const processBase: Record<string, unknown> = {
      env,
      platform: this.environment.platform,
      arch: this.environment.arch,
      version: `v${this.environment.node}`,
      versions: { node: this.environment.node },
      release: { name: 'node' },
      argv: [],
      execArgv: [],
      pid: 1,
      cwd: () => SDK_ROOT,
      nextTick: (fn: (...a: unknown[]) => void, ...args: unknown[]) => process.nextTick(fn, ...args),
      emitWarning: (warning: unknown) => self.note('process', `emitWarning ${String(warning)}`),
      on: () => processShim,
      off: () => processShim,
      once: () => processShim,
      hrtime: Object.assign(() => [Math.floor(self.now / 1000), (self.now % 1000) * 1e6], { bigint: () => BigInt(self.now) * 1000000n }),
      uptime: () => self.now / 1000,
      stdout: { write: (text: unknown) => (self.note('console', `stdout ${String(text)}`), true), isTTY: false },
      stderr: { write: (text: unknown) => (self.note('console', `stderr ${String(text)}`), true), isTTY: false },
    };
    const processShim: object = new Proxy(processBase, {
      get: (target, key) => {
        if (typeof key === 'string' && !(key in target)) self.note('process', key);
        return target[key as string];
      },
    });

    const FakeDate = class extends Date {
      constructor(...args: unknown[]) {
        if (args.length === 0) super(EPOCH + self.now);
        else super(...(args as [number]));
      }
      static override now(): number {
        return EPOCH + self.now;
      }
    };
    self.makeDate = (text) => new FakeDate(text);
    const math = Object.create(Math) as Math;
    for (const key of Object.getOwnPropertyNames(Math)) {
      Object.defineProperty(math, key, Object.getOwnPropertyDescriptor(Math, key)!);
    }
    Object.defineProperty(math, 'random', { value: () => self.nextRandom(), writable: true, configurable: true });

    const consoleShim: Record<string, unknown> = {};
    for (const level of ['log', 'info', 'warn', 'error', 'debug', 'trace']) {
      consoleShim[level] = (...args: unknown[]) => self.note('console', `${level} ${args.map((a) => (typeof a === 'string' ? a : safeText(a))).join(' ')}`);
    }
    const cryptoShim = {
      randomUUID: () => {
        self.uuid += 1;
        return `00000000-0000-4000-8000-${self.uuid.toString(16).padStart(12, '0')}`;
      },
      getRandomValues: <T extends Uint8Array>(array: T): T => {
        for (let i = 0; i < array.length; i += 1) array[i] = Math.floor(self.nextRandom() * 256);
        return array;
      },
      subtle: globalThis.crypto?.subtle,
    };
    const shadows: Record<string, unknown> = {
      process: processShim,
      fetch: (input: unknown, init?: unknown) => self.fetch(input, init as Record<string, unknown> | undefined),
      Date: FakeDate,
      Math: math,
      setTimeout: (fn: () => void, ms?: number) => self.addTimer(fn, ms ?? 0),
      clearTimeout: (id: unknown) => self.dropTimer(id),
      setInterval: (fn: () => void, ms?: number) => self.addTimer(fn, ms ?? 0, ms ?? 0),
      clearInterval: (id: unknown) => self.dropTimer(id),
      setImmediate: (fn: () => void) => self.addTimer(fn, 0),
      clearImmediate: (id: unknown) => self.dropTimer(id),
      console: consoleShim,
      crypto: cryptoShim,
      performance: { now: () => self.now, timeOrigin: EPOCH },
      navigator: undefined,
      window: undefined,
      self: undefined,
      document: undefined,
      Deno: undefined,
      Bun: undefined,
      EdgeRuntime: undefined,
      WebSocket: undefined,
      XMLHttpRequest: undefined,
      EventSource: undefined,
    };
    const overlay: Record<string | symbol, unknown> = {};
    const globalShim: object = new Proxy(overlay, {
      get: (target, key) => {
        if (key in target) return target[key];
        if (typeof key === 'string' && key in shadows) return shadows[key];
        if (key === 'globalThis' || key === 'global') return globalShim;
        return (globalThis as Record<string | symbol, unknown>)[key];
      },
      has: (target, key) => key in target || (typeof key === 'string' && key in shadows ? shadows[key] !== undefined : key in globalThis),
      set: (target, key, value) => {
        self.note('global', `set ${String(key)}`);
        target[key] = value;
        return true;
      },
    });
    shadows['globalThis'] = globalShim;
    shadows['global'] = globalShim;
    return shadows;
  }

  private nextRandom(): number {
    // xorshift32: fixed sequence, no host entropy.
    let x = this.random;
    x ^= x << 13;
    x >>>= 0;
    x ^= x >>> 17;
    x ^= x << 5;
    x >>>= 0;
    this.random = x;
    return x / 0x100000000;
  }

  // ---- virtual time ----------------------------------------------------

  private addTimer(fn: () => void, ms: number, every?: number): { ferryTimer: number; unref: () => unknown; ref: () => unknown; hasRef: () => boolean } {
    this.timerSeq += 1;
    const id = this.timerSeq;
    const entry: { at: number; fn: () => void; every?: number } = { at: this.now + Math.max(0, Number(ms) || 0), fn };
    if (every !== undefined) entry.every = Math.max(1, every);
    this.timers.set(id, entry);
    const handle = { ferryTimer: id, unref: () => handle, ref: () => handle, hasRef: () => true, [Symbol.toPrimitive]: () => id };
    return handle;
  }

  private dropTimer(id: unknown): void {
    const key = typeof id === 'number' ? id : (id as { ferryTimer?: number } | undefined)?.ferryTimer;
    if (key !== undefined) this.timers.delete(key);
  }

  /** Timers the SDK has pending, as [delay from now] in firing order. */
  pendingTimers(): number[] {
    return [...this.timers.values()].map((t) => t.at - this.now).sort((a, b) => a - b);
  }

  private fireNextTimer(): boolean {
    let best: number | undefined;
    for (const [id, timer] of this.timers) {
      if (best === undefined || timer.at < this.timers.get(best)!.at) best = id;
    }
    if (best === undefined) return false;
    const timer = this.timers.get(best)!;
    this.now = Math.max(this.now, timer.at);
    if (timer.every !== undefined) timer.at = this.now + timer.every;
    else this.timers.delete(best);
    try {
      timer.fn();
    } catch (error) {
      this.note('console', `timer threw ${safeText(error)}`);
    }
    return true;
  }

  clock(): number {
    return this.now;
  }

  resetTimers(): void {
    this.timers.clear();
  }

  /**
   * Drive a promise to completion. Virtual time advances only when the SDK
   * has nothing else runnable, so timeouts never race a canned response.
   */
  async settle(work: () => unknown): Promise<Outcome> {
    let outcome: Outcome | undefined;
    try {
      const pending = work();
      Promise.resolve(pending).then(
        (value) => {
          outcome = { kind: 'value', value };
        },
        (error: unknown) => {
          outcome = { kind: 'throw', error };
        },
      );
    } catch (error) {
      return { kind: 'throw', error };
    }
    let fired = 0;
    for (;;) {
      for (let turn = 0; turn < 40 && !outcome; turn += 1) {
        await new Promise<void>((resolve) => realSetImmediate(resolve));
      }
      if (outcome) return outcome;
      if (fired > 200 || !this.fireNextTimer()) return { kind: 'stalled' };
      fired += 1;
    }
  }

  // ---- fetch -----------------------------------------------------------

  private frames(): Frame[] {
    const holder: { stack?: string } = {};
    const limit = Error.stackTraceLimit;
    Error.stackTraceLimit = 60;
    Error.captureStackTrace(holder);
    Error.stackTraceLimit = limit;
    const out: Frame[] = [];
    for (const line of (holder.stack ?? '').split('\n')) {
      const match = /^\s*at (?:async )?(?:(.*?) \()?(\/sdk\/[^:)]+):(\d+):(\d+)\)?$/.exec(line);
      if (!match) continue;
      const file = match[2]!;
      if (file.includes('/node_modules/')) continue;
      const mapped = this.mapPosition(file, Number(match[3]), Number(match[4]));
      out.push({ fn: (match[1] ?? '').replace(/^new /, ''), file: file.slice(SDK_ROOT.length + 1), line: mapped.line, col: mapped.col });
      if (out.length >= 16) break;
    }
    return out;
  }

  /** Translate a position in transpiled code to the SDK source. */
  mapPosition(file: string, line: number, col: number): { line: number; col: number } {
    const map = this.maps.get(file);
    const segments = map?.lines[line - 1];
    if (!segments || !segments.length) return { line, col };
    let best = segments[0]!;
    for (const segment of segments) {
      if (segment[0] <= col - 1) best = segment;
      else break;
    }
    return { line: best[1] + 1, col: best[2] + 1 };
  }

  private async fetch(input: unknown, init: Record<string, unknown> | undefined): Promise<Response> {
    const stack = this.frames();
    const options = init ?? {};
    let url: string;
    let method = typeof options['method'] === 'string' ? (options['method'] as string) : 'GET';
    let headers = new Headers((options['headers'] as HeadersInit | undefined) ?? undefined);
    let bodyInput: unknown = options['body'];
    if (input instanceof Request) {
      url = input.url;
      if (options['method'] === undefined) method = input.method;
      if (options['headers'] === undefined) headers = new Headers(input.headers);
      if (bodyInput === undefined && input.body) bodyInput = new Uint8Array(await input.clone().arrayBuffer());
    } else url = String(input);
    const implied: string[] = [];
    let body: CapturedBody = { kind: 'none' };
    if (bodyInput === undefined || bodyInput === null) body = { kind: 'none' };
    else if (typeof bodyInput === 'string') {
      body = { kind: 'text', text: bodyInput };
      if (!headers.has('content-type')) {
        headers.set('content-type', 'text/plain;charset=UTF-8');
        implied.push('content-type');
      }
    } else if (bodyInput instanceof URLSearchParams) {
      body = { kind: 'text', text: bodyInput.toString() };
      if (!headers.has('content-type')) {
        headers.set('content-type', 'application/x-www-form-urlencoded;charset=UTF-8');
        implied.push('content-type');
      }
    } else if (bodyInput instanceof FormData) {
      const parts: { name: string; value?: string; file?: { name: string; type: string; text: string } }[] = [];
      for (const [name, value] of bodyInput.entries()) {
        if (typeof value === 'string') parts.push({ name, value });
        else parts.push({ name, file: { name: value.name, type: value.type, text: Buffer.from(await value.arrayBuffer()).toString('latin1') } });
      }
      body = { kind: 'form', parts };
      if (!headers.has('content-type')) {
        headers.set('content-type', 'multipart/form-data');
        implied.push('content-type');
      }
    } else if (bodyInput instanceof ArrayBuffer || ArrayBuffer.isView(bodyInput)) {
      const bytes = bodyInput instanceof ArrayBuffer ? new Uint8Array(bodyInput) : new Uint8Array(bodyInput.buffer, bodyInput.byteOffset, bodyInput.byteLength);
      body = { kind: 'bytes', hex: Buffer.from(bytes).toString('hex') };
    } else if (bodyInput instanceof Blob) {
      body = { kind: 'bytes', hex: Buffer.from(await bodyInput.arrayBuffer()).toString('hex') };
      if (!headers.has('content-type') && bodyInput.type) {
        headers.set('content-type', bodyInput.type);
        implied.push('content-type');
      }
    } else if (bodyInput instanceof ReadableStream) {
      const chunks: Buffer[] = [];
      const reader = bodyInput.getReader();
      for (;;) {
        const { done, value } = await reader.read();
        if (done) break;
        chunks.push(Buffer.from(value as Uint8Array));
      }
      body = { kind: 'bytes', hex: Buffer.concat(chunks).toString('hex') };
    } else body = { kind: 'other', what: Object.prototype.toString.call(bodyInput) };
    const captured: Captured = {
      method: method.toUpperCase(),
      url,
      headers: [...headers.entries()].sort((a, b) => (a[0] < b[0] ? -1 : a[0] > b[0] ? 1 : 0)),
      implied,
      body,
      init: Object.keys(options)
        .filter((k) => !['method', 'headers', 'body'].includes(k) && options[k] !== undefined)
        .sort(),
      stack,
      at: this.now,
    };
    const index = this.calls.length;
    this.calls.push(captured);
    const signal = options['signal'] as AbortSignal | undefined;
    if (signal?.aborted) throw signal.reason;
    const canned = this.responder(captured, index);
    if (canned.fail !== undefined) throw new TypeError(canned.fail);
    const nullBody = canned.status === 204 || canned.status === 205 || canned.status === 304;
    return new Response(nullBody ? null : (canned.body ?? null), { status: canned.status, headers: canned.headers ?? [] });
  }

  // ---- modules ---------------------------------------------------------

  private resolveFile(base: string): string | undefined {
    const files = this.inputs.files;
    const candidates = [base, `${base}.ts`, `${base}.tsx`, `${base}.mts`, `${base}.js`, `${base}.mjs`, `${base}.cjs`, `${base}.json`];
    if (/\.[cm]?js$/.test(base)) candidates.push(base.replace(/\.([cm]?)js$/, '.$1ts'), base.replace(/\.js$/, '.tsx'));
    for (const suffix of ['index.ts', 'index.tsx', 'index.js', 'index.mjs', 'index.cjs']) candidates.push(`${base}/${suffix}`);
    return candidates.find((c) => files.has(c));
  }

  private resolvePackage(name: string, subpath: string): string | undefined {
    const root = `${SDK_ROOT}/node_modules/${name}`;
    const manifestBytes = this.inputs.files.get(`${root}/package.json`);
    if (!manifestBytes) return undefined;
    const manifest = JSON.parse(manifestBytes.toString('utf8')) as Record<string, unknown>;
    const pick = (target: unknown): string | undefined => {
      if (typeof target === 'string') return target;
      if (Array.isArray(target)) return target.map(pick).find(Boolean);
      if (target && typeof target === 'object') {
        const conditions = target as Record<string, unknown>;
        for (const key of ['require', 'node', 'default', 'import']) {
          if (key in conditions) {
            const found = pick(conditions[key]);
            if (found) return found;
          }
        }
      }
      return undefined;
    };
    const exportsField = manifest['exports'];
    if (exportsField !== undefined) {
      const key = subpath ? `./${subpath}` : '.';
      const table = typeof exportsField === 'object' && exportsField !== null && Object.keys(exportsField).some((k) => k.startsWith('.')) ? (exportsField as Record<string, unknown>) : { '.': exportsField };
      const target = pick(table[key]);
      if (target) return this.resolveFile(posix.join(root, target));
    }
    if (subpath) return this.resolveFile(posix.join(root, subpath));
    const main = typeof manifest['main'] === 'string' ? (manifest['main'] as string) : 'index.js';
    return this.resolveFile(posix.join(root, main));
  }

  private resolve(from: string, specifier: string): { file?: string; builtin?: string; stub?: string } {
    if (specifier.startsWith('.') || specifier.startsWith('/')) {
      const base = specifier.startsWith('/') ? specifier : posix.join(posix.dirname(from), specifier);
      const file = this.resolveFile(base);
      if (file) return { file };
      return { stub: specifier };
    }
    for (const [pattern, targets] of this.paths) {
      const match = pattern.exec(specifier);
      if (!match) continue;
      for (const target of targets) {
        const file = this.resolveFile(posix.join(SDK_ROOT, target.replace('*', match[1] ?? '')));
        if (file) return { file };
      }
    }
    const bare = specifier.replace(/^node:/, '');
    if (specifier.startsWith('node:') || hostRequire('node:module').builtinModules.includes(bare)) return { builtin: bare };
    const parts = specifier.split('/');
    const name = specifier.startsWith('@') ? parts.slice(0, 2).join('/') : parts[0]!;
    const file = this.resolvePackage(name, parts.slice(specifier.startsWith('@') ? 2 : 1).join('/'));
    if (file) return { file };
    return { stub: specifier };
  }

  /** A module that records each use and yields inert values. */
  private inert(label: string, kind: 'builtin' | 'stub'): unknown {
    const self = this;
    const make = (path: string): unknown =>
      new Proxy(function inertValue() {}, {
        get: (_t, key) => {
          if (key === '__esModule') return true;
          if (key === 'then' || typeof key === 'symbol') return undefined;
          self.note(kind, `${path}.${key}`);
          return make(`${path}.${key}`);
        },
        apply: () => {
          const error = new Error(`ferry sandbox: ${path} is not available`) as Error & { code: string };
          error.code = 'ENOENT';
          throw error;
        },
        construct: () => {
          throw new Error(`ferry sandbox: ${path} is not available`);
        },
      });
    return make(label);
  }

  require(from: string, specifier: string): unknown {
    const resolved = this.resolve(from, specifier);
    if (resolved.builtin !== undefined) {
      if (BUILTIN_REAL.has(resolved.builtin)) return hostRequire(`node:${resolved.builtin}`);
      this.note('builtin', `import node:${resolved.builtin}`);
      return this.inert(`node:${resolved.builtin}`, 'builtin');
    }
    if (resolved.stub !== undefined) {
      this.note('stub', `import ${resolved.stub}`);
      return this.inert(resolved.stub, 'stub');
    }
    return this.load(resolved.file!);
  }

  load(file: string): unknown {
    const cached = this.modules.get(file);
    if (cached) return cached.exports;
    const bytes = this.inputs.files.get(file);
    if (!bytes) throw new Error(`sandbox: ${file} is not in the pinned inputs`);
    const module = { exports: {} as unknown };
    this.modules.set(file, module);
    if (file.endsWith('.json')) {
      module.exports = JSON.parse(bytes.toString('utf8'));
      return module.exports;
    }
    const ts = this.inputs.ts;
    const output = ts.transpileModule(bytes.toString('utf8'), { fileName: file, compilerOptions: this.compilerOptions as never });
    if (output.sourceMapText) this.maps.set(file, decodeMappings((JSON.parse(output.sourceMapText) as { mappings: string }).mappings));
    const code = output.outputText.replace(/\n\/\/# sourceMappingURL=.*$/, '');
    const wrapper = vm.compileFunction(code, ['exports', 'require', 'module', '__filename', '__dirname', ...this.shadowNames], { filename: file });
    wrapper.call(
      module.exports,
      module.exports,
      (specifier: string) => this.require(file, specifier),
      module,
      file,
      posix.dirname(file),
      ...this.shadowNames.map((name) => this.shadows[name]),
    );
    return module.exports;
  }
}

/** A fixed instant: the sandbox clock starts here. */
export const EPOCH = Date.UTC(2000, 0, 1);

export function safeText(value: unknown): string {
  try {
    if (value instanceof Error) return `${value.name}: ${value.message}`;
    const text = JSON.stringify(value);
    return text === undefined ? String(value) : text.length > 300 ? `${text.slice(0, 297)}...` : text;
  } catch {
    return String(value);
  }
}

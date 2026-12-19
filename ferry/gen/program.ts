// A TypeScript program over pinned bytes only. The compiler, its library
// declarations, the SDK tree and any pinned packages all live in one virtual
// file system, so no host file can influence analysis.

import { createRequire } from 'node:module';
import { posix } from 'node:path';
import vm from 'node:vm';
import type * as TS from './typescript.d.ts';
import { type Pins, type Tools, type Tree, gunzip, readPinned, untar } from './store.ts';

export type Ts = typeof TS;

export const SDK_ROOT = '/sdk';
export const LIB_ROOT = '/ts/lib';

export interface Inputs {
  pins: Pins;
  tools: Tools;
  /** Virtual absolute path to bytes. */
  files: Map<string, Buffer>;
  /** SDK-relative path to bytes, for evidence and hashing. */
  sdk: Tree;
  spec: Buffer;
  ts: Ts;
}

/** Evaluate the pinned compiler from memory. */
function loadCompiler(tree: Tree): Ts {
  const source = tree.get('lib/typescript.js');
  if (!source) throw new Error('pinned typescript archive has no lib/typescript.js');
  const filename = `${LIB_ROOT}/typescript.js`;
  const wrapper = vm.compileFunction(source.toString('utf8'), ['exports', 'require', 'module', '__filename', '__dirname'], {
    filename,
  });
  const module = { exports: {} as Record<string, unknown> };
  wrapper(module.exports, createRequire(import.meta.url), module, filename, LIB_ROOT);
  return module.exports as unknown as Ts;
}

export function loadInputs(pins: Pins, tools: Tools): Inputs {
  const files = new Map<string, Buffer>();
  const compiler = untar(readPinned(tools.packages['typescript']!));
  for (const [path, bytes] of compiler) {
    if (path.startsWith('lib/') && path.endsWith('.d.ts') && !path.slice(4).includes('/')) {
      files.set(`${LIB_ROOT}/${path.slice(4)}`, bytes);
    }
  }
  const sdk = untar(readPinned(pins.sdk));
  for (const [path, bytes] of sdk) files.set(`${SDK_ROOT}/${path}`, bytes);
  for (const name of Object.keys(pins.packages).sort()) {
    for (const [path, bytes] of untar(readPinned(pins.packages[name]!))) {
      files.set(`${SDK_ROOT}/node_modules/${name}/${path}`, bytes);
    }
  }
  let spec: Buffer;
  if (pins.spec.within === 'sdk') {
    const found = sdk.get(pins.spec.path);
    if (!found) throw new Error(`specification ${pins.spec.path} is not in the SDK archive`);
    spec = found;
  } else {
    const tree = untar(readPinned({ source: pins.spec.source!, sha256: pins.spec.sha256! }));
    const found = tree.get(pins.spec.path);
    if (!found) throw new Error(`specification ${pins.spec.path} is not in its archive`);
    spec = found;
  }
  if (pins.spec.gzip) spec = gunzip(spec);
  return { pins, tools, files, sdk, spec, ts: loadCompiler(compiler) };
}

export interface Program {
  ts: Ts;
  program: TS.Program;
  checker: TS.TypeChecker;
  options: TS.CompilerOptions;
  host: TS.CompilerHost;
}

function directories(files: Map<string, Buffer>): Set<string> {
  const dirs = new Set<string>(['/']);
  for (const path of files.keys()) {
    let dir = posix.dirname(path);
    while (!dirs.has(dir)) {
      dirs.add(dir);
      dir = posix.dirname(dir);
    }
  }
  return dirs;
}

/** Compiler options from the SDK's own tsconfig, with the SDK root as base. */
function sdkOptions(ts: Ts, files: Map<string, Buffer>, tsconfig: string): TS.CompilerOptions {
  const path = `${SDK_ROOT}/${tsconfig}`;
  const bytes = files.get(path);
  if (!bytes) return {};
  const parsed = ts.parseConfigFileTextToJson(path, bytes.toString('utf8'));
  const converted = ts.convertCompilerOptionsFromJson(parsed.config?.compilerOptions ?? {}, SDK_ROOT, path);
  return converted.options;
}

export function createProgram(inputs: Inputs, entries: string[], tsconfig: string): Program {
  const { ts, files } = inputs;
  const dirs = directories(files);
  const options: TS.CompilerOptions = {
    ...sdkOptions(ts, files, tsconfig),
    noEmit: true,
    skipLibCheck: true,
    typeRoots: [`${SDK_ROOT}/node_modules/@types`],
    incremental: false,
    composite: false,
    declaration: false,
  };
  // Ambient type packages count only when pinned.
  const base = sdkOptions(ts, files, tsconfig);
  options.types = (base.types ?? []).filter((name) => files.has(`${SDK_ROOT}/node_modules/@types/${name}/package.json`));
  const cache = new Map<string, TS.SourceFile>();
  const host: TS.CompilerHost = {
    fileExists: (path) => files.has(path),
    readFile: (path) => files.get(path)?.toString('utf8'),
    directoryExists: (path) => dirs.has(path.replace(/\/$/, '') || '/'),
    getDirectories: (path) => {
      const base = path.replace(/\/$/, '');
      const out: string[] = [];
      for (const dir of dirs) if (posix.dirname(dir) === base && dir !== base) out.push(posix.basename(dir));
      return out.sort();
    },
    getSourceFile: (path, languageVersion) => {
      const cached = cache.get(path);
      if (cached) return cached;
      const bytes = files.get(path);
      if (!bytes) return undefined;
      const file = ts.createSourceFile(path, bytes.toString('utf8'), languageVersion, true);
      cache.set(path, file);
      return file;
    },
    getDefaultLibFileName: (o) => `${LIB_ROOT}/${ts.getDefaultLibFileName(o)}`,
    getDefaultLibLocation: () => LIB_ROOT,
    writeFile: () => undefined,
    getCurrentDirectory: () => SDK_ROOT,
    getCanonicalFileName: (name) => name,
    useCaseSensitiveFileNames: () => true,
    getNewLine: () => '\n',
    realpath: (path) => path,
  };
  const program = ts.createProgram({ rootNames: entries.map((e) => `${SDK_ROOT}/${e}`), options, host });
  return { ts, program, checker: program.getTypeChecker(), options, host };
}

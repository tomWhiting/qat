// The public surface of an SDK: what the entry module exports, the methods
// reachable from the client object, and the types they mention.

import type * as TS from './typescript.d.ts';
import type { CallFact, ClientFact, ExportFact, Inventory, LiteralFact, Operation, Param } from './ir.ts';
import { Lowerer, locOf } from './lower.ts';
import { type Program, SDK_ROOT } from './program.ts';

export interface SurfaceSettings {
  entry: string;
  /** Name of the client class as exported from the entry. */
  client: string;
  tsconfig: string;
  /** Members matching this pattern are internal by the SDK's own convention. */
  internal?: string;
}

function inSdk(node: TS.Node): boolean {
  const name = node.getSourceFile().fileName;
  return name.startsWith(`${SDK_ROOT}/`) && !name.includes('/node_modules/');
}

export function takeInventory(p: Program, settings: SurfaceSettings): { inventory: Inventory; lowerer: Lowerer } {
  const { ts, checker, program } = p;
  const lowerer = new Lowerer(p);
  const F = ts.SymbolFlags;
  const entry = program.getSourceFile(`${SDK_ROOT}/${settings.entry}`);
  if (!entry) throw new Error(`entry ${settings.entry} is not in the SDK`);
  const moduleSymbol = checker.getSymbolAtLocation(entry);
  if (!moduleSymbol) throw new Error(`entry ${settings.entry} is not a module`);
  const internal = settings.internal ? new RegExp(settings.internal) : undefined;

  // ---- exports -----------------------------------------------------------
  const exports: ExportFact[] = [];
  const seenExport = new Set<string>();
  const visitExports = (symbols: TS.Symbol[], prefix: string, depth: number): void => {
    for (const exported of [...symbols].sort((a, b) => (a.name < b.name ? -1 : a.name > b.name ? 1 : 0))) {
      const symbol = lowerer.resolve(exported);
      const name = prefix ? `${prefix}.${exported.name}` : exported.name;
      const decl = symbol.declarations?.[0];
      if (!decl) {
        exports.push({ name, kind: 'other', loc: locOf(exported.declarations?.[0] ?? entry) });
        continue;
      }
      const key = `${name}@${locOf(decl).file}:${locOf(decl).start}`;
      if (seenExport.has(key)) continue;
      seenExport.add(key);
      const fact: ExportFact = { name, kind: 'other', loc: locOf(decl) };
      const doc = ts.displayPartsToString(symbol.getDocumentationComment(checker)).trim();
      if (doc) fact.doc = doc;
      if (symbol.flags & F.Class) fact.kind = 'class';
      else if (symbol.flags & F.Function) fact.kind = 'function';
      else if (symbol.flags & F.Interface) fact.kind = 'interface';
      else if (symbol.flags & F.TypeAlias) fact.kind = 'type';
      else if (symbol.flags & F.Enum) fact.kind = 'enum';
      else if (symbol.flags & F.Variable) fact.kind = 'const';
      else if (symbol.flags & (F.NamespaceModule | F.ValueModule)) fact.kind = 'namespace';
      if (symbol.flags & (F.Interface | F.TypeAlias | F.Enum) && inSdk(decl)) {
        const generic = (decl as TS.InterfaceDeclaration).typeParameters?.length ?? 0;
        if (generic === 0) {
          const ref = lowerer.refSymbol(symbol, []);
          if (ref.k === 'ref') fact.def = ref.id;
        }
      }
      exports.push(fact);
      if (symbol.flags & (F.NamespaceModule | F.ValueModule) && depth < 4) {
        visitExports(checker.getExportsOfModule(symbol), name, depth + 1);
      }
    }
  };
  visitExports(checker.getExportsOfModule(moduleSymbol), '', 0);

  // ---- client ------------------------------------------------------------
  const clientExport = checker.getExportsOfModule(moduleSymbol).find((s) => s.name === settings.client);
  if (!clientExport) throw new Error(`entry does not export ${settings.client}`);
  const clientSymbol = lowerer.resolve(clientExport);
  const clientDecl = (clientSymbol.declarations ?? []).find(ts.isClassDeclaration);
  if (!clientDecl) throw new Error(`${settings.client} is not a class`);

  const paramsOf = (decl: TS.SignatureDeclaration, owner: string): Param[] =>
    decl.parameters.map((param, i) => {
      const name = ts.isIdentifier(param.name) ? param.name.text : `arg${i}`;
      const hint = `${owner}.${name}`;
      const raw = param.type ? lowerer.lowerNode(param.type, new Map(), hint) : lowerer.lowerType(checker.getTypeAtLocation(param), hint, param);
      const stripped = lowerer.stripUndefined(raw);
      return {
        name,
        optional: Boolean(param.questionToken) || Boolean(param.initializer) || stripped.had,
        rest: Boolean(param.dotDotDotToken),
        type: stripped.type,
        loc: locOf(param),
      };
    });

  const ctor = clientDecl.members.find(ts.isConstructorDeclaration);
  const client: ClientFact = {
    name: settings.client,
    loc: locOf(clientDecl.name ?? clientDecl),
    constructorParams: ctor ? paramsOf(ctor, settings.client) : [],
    properties: [],
  };
  if (!ctor) {
    // An inherited constructor: take the nearest declared one.
    const signatures = checker.getSignaturesOfType(checker.getTypeOfSymbolAtLocation(clientSymbol, clientDecl), ts.SignatureKind.Construct);
    const declared = signatures[0]?.declaration;
    if (declared && ts.isConstructorDeclaration(declared)) client.constructorParams = paramsOf(declared, settings.client);
  }

  const operations: Operation[] = [];
  const firstPath = new Map<TS.Symbol, string[]>();
  const aliasPrefixes: { alias: string[]; canonical: string[] }[] = [];

  const bodyFacts = (impl: TS.FunctionLikeDeclaration): { calls: CallFact[]; literals: LiteralFact[]; touched: string[] } => {
    const calls: CallFact[] = [];
    const literals: LiteralFact[] = [];
    const touched = new Set<string>();
    const roots = new Map<TS.Symbol, string>();
    impl.parameters.forEach((param) => {
      const symbol = ts.isIdentifier(param.name) ? checker.getSymbolAtLocation(param.name) : undefined;
      if (symbol && ts.isIdentifier(param.name)) roots.set(symbol, param.name.text);
    });
    const chain = (node: TS.Expression): string | undefined => {
      if (ts.isIdentifier(node)) {
        const symbol = checker.getSymbolAtLocation(node);
        return symbol ? roots.get(symbol) : undefined;
      }
      if (ts.isPropertyAccessExpression(node)) {
        const base = chain(node.expression);
        return base === undefined ? undefined : `${base}.${node.name.text}`;
      }
      if (ts.isNonNullExpression(node) || ts.isParenthesizedExpression(node) || ts.isAsExpression(node)) return chain(node.expression);
      return undefined;
    };
    const visit = (node: TS.Node): void => {
      if (ts.isVariableDeclaration(node) && node.initializer && ts.isObjectBindingPattern(node.name)) {
        const base = chain(node.initializer);
        if (base !== undefined) {
          for (const element of node.name.elements) {
            const key = element.propertyName ?? element.name;
            if (!ts.isIdentifier(element.name)) continue;
            const symbol = checker.getSymbolAtLocation(element.name);
            if (!symbol) continue;
            if (element.dotDotDotToken) roots.set(symbol, base);
            else if (ts.isIdentifier(key) || ts.isStringLiteral(key)) {
              roots.set(symbol, `${base}.${key.text}`);
              touched.add(`${base}.${key.text}`);
            }
          }
        }
      }
      if (ts.isPropertyAccessExpression(node)) {
        const path = chain(node);
        if (path !== undefined && path.includes('.')) touched.add(path);
      }
      if (ts.isCallExpression(node) || ts.isNewExpression(node)) {
        const fact: CallFact = { callee: clipText(node.expression.getText()), loc: locOf(node) };
        const target = checker.getResolvedSignature(node)?.declaration;
        if (target && !ts.isJSDocSignature(target)) {
          fact.target = locOf(target);
          const named = (target as TS.FunctionLikeDeclaration).name;
          if (named) fact.targetName = named.getText();
        }
        calls.push(fact);
      }
      if ((ts.isStringLiteral(node) || ts.isNoSubstitutionTemplateLiteral(node) || ts.isTemplateExpression(node)) && node.getText().includes('/')) {
        literals.push({ text: clipText(node.getText()), loc: locOf(node) });
      }
      ts.forEachChild(node, visit);
    };
    if (impl.body) visit(impl.body);
    return { calls, literals, touched: [...touched].sort() };
  };

  const isHidden = (decl: TS.Declaration | undefined): boolean => {
    if (!decl) return false;
    const flags = ts.getCombinedModifierFlags(decl);
    return Boolean(flags & (ts.ModifierFlags.Private | ts.ModifierFlags.Protected));
  };

  const walk = (classSymbol: TS.Symbol, classDecl: TS.ClassDeclaration, path: string[], stack: TS.Symbol[]): void => {
    firstPath.set(classSymbol, path);
    const instance = checker.getDeclaredTypeOfSymbol(classSymbol);
    for (const prop of checker.getPropertiesOfType(instance)) {
      const decl = prop.valueDeclaration ?? prop.declarations?.[0];
      if (!decl || isHidden(decl)) continue;
      if (prop.name.startsWith('#') || prop.name.startsWith('__@') || prop.name.startsWith('__#')) continue;
      const here = [...path, prop.name];
      const type = checker.getTypeOfSymbolAtLocation(prop, classDecl);
      const signatures = checker.getSignaturesOfType(type, ts.SignatureKind.Call);
      const owner = decl.parent && ts.isClassDeclaration(decl.parent) ? (decl.parent.name?.text ?? '?') : classSymbol.name;
      if (signatures.length) {
        const impl = (prop.declarations ?? []).find((d) => (ts.isMethodDeclaration(d) || ts.isFunctionLike(d)) && Boolean((d as TS.FunctionLikeDeclaration).body)) as
          | TS.FunctionLikeDeclaration
          | undefined;
        const arrow = ts.isPropertyDeclaration(decl) && decl.initializer && ts.isFunctionLike(decl.initializer) ? (decl.initializer as TS.FunctionLikeDeclaration) : undefined;
        const body = impl ?? arrow;
        const facts = body ? bodyFacts(body) : { calls: [], literals: [], touched: [] };
        signatures.forEach((signature, overload) => {
          const sigDecl = signature.declaration;
          const where = sigDecl && !ts.isJSDocSignature(sigDecl) ? sigDecl : decl;
          const returned = checker.getReturnTypeOfSignature(signature);
          const awaited = checker.getAwaitedType(returned) ?? returned;
          const hint = `${owner}.${prop.name}`;
          const op: Operation = {
            id: `${here.join('.')}#${overload}`,
            path: here,
            owner,
            method: prop.name,
            overload,
            overloads: signatures.length,
            loc: locOf(where),
            params: sigDecl && !ts.isJSDocSignature(sigDecl) ? paramsOf(sigDecl, hint) : [],
            returns: { k: 'json', why: checker.typeToString(returned, undefined, ts.TypeFormatFlags.NoTruncation) },
            awaited: lowerer.lowerType(awaited, `${hint}.result`, where),
            throws: [],
            aliases: [],
            ...facts,
          };
          if (body) op.body = locOf(body);
          if (owner !== classSymbol.name) op.inherited = owner;
          const doc = ts.displayPartsToString(signature.getDocumentationComment(checker)).trim();
          if (doc) op.doc = doc;
          for (const tag of signature.getJsDocTags()) {
            const text = ts.displayPartsToString(tag.text).trim();
            if (tag.name === 'deprecated') op.deprecated = text;
            if (tag.name === 'throws') op.throws.push(text.replace(/^\{|\}$/g, ''));
          }
          operations.push(op);
        });
        continue;
      }
      const target = type.symbol;
      const targetDecl = target?.declarations?.find(ts.isClassDeclaration);
      if (target && targetDecl && target.flags & F.Class && inSdk(targetDecl)) {
        const known = firstPath.get(target);
        if (known) {
          aliasPrefixes.push({ alias: here, canonical: known });
          client.properties.push({ path: here, type: { k: 'json', why: 'resource' }, loc: locOf(decl), note: `same object as ${known.join('.') || 'the client'}` });
          continue;
        }
        if (stack.includes(target)) continue;
        if (internal?.test(prop.name)) {
          client.properties.push({ path: here, type: { k: 'json', why: 'resource' }, loc: locOf(decl), note: 'internal by naming convention' });
          continue;
        }
        walk(target, targetDecl, here, [...stack, target]);
        continue;
      }
      client.properties.push({ path: here, type: lowerer.stripUndefined(lowerer.lowerType(type, `${classSymbol.name}.${prop.name}`, decl)).type, loc: locOf(decl) });
    }
  };
  walk(clientSymbol, clientDecl, [], [clientSymbol]);

  for (const op of operations) {
    for (const { alias, canonical } of aliasPrefixes) {
      if (canonical.every((segment, i) => op.path[i] === segment)) op.aliases.push([...alias, ...op.path.slice(canonical.length)]);
    }
  }

  const diagnostics = ts
    .getPreEmitDiagnostics(program)
    .filter((d) => d.file && inSdk(d.file) && d.category === ts.DiagnosticCategory.Error)
    .map((d) => ({
      file: d.file!.fileName.slice(SDK_ROOT.length + 1),
      line: d.file!.getLineAndCharacterOfPosition(d.start ?? 0).line + 1,
      code: d.code,
      message: ts.flattenDiagnosticMessageText(d.messageText, ' ').slice(0, 200),
    }));

  const defs: Inventory['defs'] = {};
  for (const id of [...lowerer.defs.keys()].sort()) defs[id] = lowerer.defs.get(id)!;
  return { inventory: { client, operations, defs, exports, diagnostics }, lowerer };
}

function clipText(text: string): string {
  const one = text.replace(/\s+/g, ' ');
  return one.length > 200 ? `${one.slice(0, 197)}...` : one;
}

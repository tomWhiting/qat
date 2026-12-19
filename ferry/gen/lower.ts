// Lower TypeScript declarations to the type facts in ir.ts. Declarations are
// walked syntactically so names and ranges survive; the checker resolves every
// reference and evaluates the type operators the walk does not model.

import { createHash } from 'node:crypto';
import type * as TS from './typescript.d.ts';
import type { Def, DefBody, Field, Loc, TypeRef, UnsupportedMember } from './ir.ts';
import { typeKey } from './ir.ts';
import { type Program, SDK_ROOT } from './program.ts';

type Env = Map<TS.Symbol, TypeRef>;

const MAX_DEPTH = 60;

export function locOf(node: TS.Node): Loc {
  const file = node.getSourceFile();
  const start = node.getStart(file, false);
  const end = node.getEnd();
  const a = file.getLineAndCharacterOfPosition(start);
  const b = file.getLineAndCharacterOfPosition(end);
  const name = file.fileName.startsWith(`${SDK_ROOT}/`) ? file.fileName.slice(SDK_ROOT.length + 1) : file.fileName;
  return { file: name, start, end, line: a.line + 1, col: a.character + 1, endLine: b.line + 1, endCol: b.character + 1 };
}

function hash8(text: string): string {
  return createHash('sha256').update(text).digest('hex').slice(0, 8);
}

export class Lowerer {
  readonly defs = new Map<string, Def>();
  private readonly ts: typeof TS;
  private readonly checker: TS.TypeChecker;
  private readonly envs: Env[] = [];
  private depth = 0;
  /** Alias whose own declared type is being lowered: it must not refer to itself. */
  private topAlias: string | undefined;

  constructor(program: Program) {
    this.ts = program.ts;
    this.checker = program.checker;
  }

  // ---- symbols ---------------------------------------------------------

  resolve(symbol: TS.Symbol): TS.Symbol {
    return symbol.flags & this.ts.SymbolFlags.Alias ? this.checker.getAliasedSymbol(symbol) : symbol;
  }

  /** Declared outside the SDK's own sources: the compiler library or a pinned package. */
  private isLib(symbol: TS.Symbol): boolean {
    const decls = symbol.declarations ?? [];
    return (
      decls.length > 0 &&
      decls.every((d) => {
        const name = d.getSourceFile().fileName;
        return !name.startsWith(`${SDK_ROOT}/`) || name.includes('/node_modules/');
      })
    );
  }

  qualifiedName(symbol: TS.Symbol): string {
    const full = this.checker.getFullyQualifiedName(symbol);
    return full.replace(/^"[^"]*"\./, '');
  }

  private defId(symbol: TS.Symbol, args: TypeRef[]): string {
    const decl = symbol.declarations?.[0];
    const file = decl ? locOf(decl).file : '?';
    const suffix = args.length ? `<${args.map(typeKey).join(',')}>` : '';
    return `${file}#${this.qualifiedName(symbol)}${suffix}`;
  }

  private displayName(symbol: TS.Symbol, args: TypeRef[]): string {
    const suffix = args.length ? `<${args.map((a) => this.display(a)).join(', ')}>` : '';
    return `${this.qualifiedName(symbol)}${suffix}`;
  }

  display(t: TypeRef): string {
    switch (t.k) {
      case 'ref':
        return this.defs.get(t.id)?.name ?? t.id;
      case 'array':
        return `Array<${this.display(t.of)}>`;
      case 'map':
        return `Record<string, ${this.display(t.of)}>`;
      case 'nullable':
        return `${this.display(t.of)} | null`;
      case 'union':
        return t.of.map((m) => this.display(m)).join(' | ');
      case 'intersection':
        return t.of.map((m) => this.display(m)).join(' & ');
      case 'tuple':
        return `[${t.of.map((m) => this.display(m)).join(', ')}]`;
      case 'lit':
        return JSON.stringify(t.v);
      case 'json':
        return 'unknown';
      case 'date':
        return 'Date';
      case 'unsupported':
        return t.what;
      default:
        return t.k;
    }
  }

  private docOf(symbol: TS.Symbol | undefined): { doc?: string; deprecated?: string } {
    if (!symbol) return {};
    const out: { doc?: string; deprecated?: string } = {};
    const doc = this.ts.displayPartsToString(symbol.getDocumentationComment(this.checker)).trim();
    if (doc) out.doc = doc;
    for (const tag of symbol.getJsDocTags(this.checker)) {
      if (tag.name === 'deprecated') out.deprecated = this.ts.displayPartsToString(tag.text).trim();
    }
    return out;
  }

  // ---- unions ----------------------------------------------------------

  union(members: TypeRef[]): TypeRef {
    const flat: TypeRef[] = [];
    const seen = new Set<string>();
    let nullable = false;
    const push = (t: TypeRef): void => {
      if (t.k === 'union') {
        t.of.forEach(push);
        return;
      }
      if (t.k === 'nullable') {
        nullable = true;
        push(t.of);
        return;
      }
      if (t.k === 'null') {
        nullable = true;
        return;
      }
      if (t.k === 'never') return;
      const key = typeKey(t);
      if (seen.has(key)) return;
      seen.add(key);
      flat.push(t);
    };
    members.forEach(push);
    const hasTrue = flat.findIndex((t) => t.k === 'lit' && t.v === true);
    const hasFalse = flat.findIndex((t) => t.k === 'lit' && t.v === false);
    if (hasTrue >= 0 && hasFalse >= 0) {
      const at = Math.min(hasTrue, hasFalse);
      const rest = flat.filter((t) => !(t.k === 'lit' && typeof t.v === 'boolean'));
      rest.splice(Math.min(at, rest.length), 0, { k: 'boolean' });
      flat.length = 0;
      flat.push(...rest);
    }
    let core: TypeRef;
    if (flat.length === 0) core = nullable ? { k: 'null' } : { k: 'never' };
    else if (flat.length === 1) core = flat[0]!;
    else core = { k: 'union', of: flat };
    if (nullable && core.k !== 'null') return { k: 'nullable', of: core };
    return core;
  }

  /** Remove `undefined` from the top of a type. Absence is carried by the member. */
  stripUndefined(t: TypeRef): { type: TypeRef; had: boolean } {
    if (t.k === 'undefined') return { type: { k: 'never' }, had: true };
    if (t.k === 'nullable') {
      const inner = this.stripUndefined(t.of);
      if (!inner.had) return { type: t, had: false };
      return { type: inner.type.k === 'never' ? { k: 'null' } : { k: 'nullable', of: inner.type }, had: true };
    }
    if (t.k === 'union' && t.of.some((m) => m.k === 'undefined')) {
      return { type: this.union(t.of.filter((m) => m.k !== 'undefined')), had: true };
    }
    return { type: t, had: false };
  }

  // ---- syntactic walk --------------------------------------------------

  lowerNode(node: TS.TypeNode, env: Env, hint: string): TypeRef {
    const ts = this.ts;
    const K = ts.SyntaxKind;
    if (node.kind !== K.TypeReference && node.kind !== K.ParenthesizedType && !isOperator(ts, node)) this.topAlias = undefined;
    switch (node.kind) {
      case K.StringKeyword:
        return { k: 'string' };
      case K.NumberKeyword:
        return { k: 'number' };
      case K.BooleanKeyword:
        return { k: 'boolean' };
      case K.UndefinedKeyword:
      case K.VoidKeyword:
        return { k: 'undefined' };
      case K.NeverKeyword:
        return { k: 'never' };
      case K.AnyKeyword:
        return { k: 'json', why: 'any' };
      case K.UnknownKeyword:
        return { k: 'json', why: 'unknown' };
      case K.ObjectKeyword:
        return { k: 'json', why: 'object' };
      case K.BigIntKeyword:
      case K.SymbolKeyword:
        return { k: 'unsupported', what: node.getText(), text: node.getText(), loc: locOf(node) };
      case K.LiteralType: {
        const lit = (node as TS.LiteralTypeNode).literal;
        if (lit.kind === K.NullKeyword) return { k: 'null' };
        if (lit.kind === K.TrueKeyword) return { k: 'lit', v: true };
        if (lit.kind === K.FalseKeyword) return { k: 'lit', v: false };
        if (ts.isStringLiteral(lit) || ts.isNoSubstitutionTemplateLiteral(lit)) return { k: 'lit', v: lit.text };
        if (ts.isNumericLiteral(lit)) return { k: 'lit', v: Number(lit.text) };
        if (ts.isPrefixUnaryExpression(lit) && ts.isNumericLiteral(lit.operand)) {
          return { k: 'lit', v: lit.operator === K.MinusToken ? -Number(lit.operand.text) : Number(lit.operand.text) };
        }
        break;
      }
      case K.ArrayType:
        return { k: 'array', of: this.lowerNode((node as TS.ArrayTypeNode).elementType, env, `${hint}.item`) };
      case K.TupleType: {
        const elements = (node as TS.TupleTypeNode).elements;
        if (elements.some((e) => e.kind === K.RestType || e.kind === K.OptionalType)) break;
        return {
          k: 'tuple',
          of: elements.map((e, i) =>
            this.lowerNode(ts.isNamedTupleMember(e) ? e.type : e, env, `${hint}.${i}`),
          ),
        };
      }
      case K.UnionType:
        return this.union((node as TS.UnionTypeNode).types.map((m, i) => this.lowerNode(m, env, `${hint}.variant${i}`)));
      case K.IntersectionType: {
        const parts = (node as TS.IntersectionTypeNode).types;
        // `string & {}` keeps a string open while preserving literal suggestions.
        if (
          parts.length === 2 &&
          parts.some((p) => p.kind === K.StringKeyword) &&
          parts.some((p) => ts.isTypeLiteralNode(p) && p.members.length === 0)
        ) {
          return { k: 'string', open: true };
        }
        return { k: 'intersection', of: parts.map((m, i) => this.lowerNode(m, env, `${hint}.part${i}`)) };
      }
      case K.ParenthesizedType:
        return this.lowerNode((node as TS.ParenthesizedTypeNode).type, env, hint);
      case K.TypeLiteral:
        return this.anonymousObject(node as TS.TypeLiteralNode, env, hint);
      case K.TypeOperator: {
        const op = node as TS.TypeOperatorNode;
        if (op.operator === K.ReadonlyKeyword) return this.lowerNode(op.type, env, hint);
        break;
      }
      case K.FunctionType:
      case K.ConstructorType:
        return { k: 'unsupported', what: 'function', text: clip(node.getText()), loc: locOf(node) };
      case K.TypeReference:
        return this.lowerReference(node as TS.TypeReferenceNode, env, hint);
      case K.ExpressionWithTypeArguments: {
        const e = node as TS.ExpressionWithTypeArguments;
        const symbol = this.checker.getSymbolAtLocation(e.expression);
        if (!symbol) break;
        return this.lowerSymbolReference(this.resolve(symbol), e.typeArguments, env, hint, node);
      }
      default:
        break;
    }
    // Operators the walk does not model are evaluated by the checker.
    return this.viaChecker(node, env, hint);
  }

  private viaChecker(node: TS.TypeNode, env: Env, hint: string): TypeRef {
    this.envs.push(env);
    try {
      return this.lowerType(this.checker.getTypeFromTypeNode(node), hint, node);
    } finally {
      this.envs.pop();
    }
  }

  private lowerReference(node: TS.TypeReferenceNode, env: Env, hint: string): TypeRef {
    const found = this.checker.getSymbolAtLocation(node.typeName);
    if (!found) {
      return { k: 'unsupported', what: 'unresolved reference', text: clip(node.getText()), loc: locOf(node) };
    }
    return this.lowerSymbolReference(this.resolve(found), node.typeArguments, env, hint, node);
  }

  private lowerSymbolReference(
    symbol: TS.Symbol,
    typeArguments: TS.NodeArray<TS.TypeNode> | undefined,
    env: Env,
    hint: string,
    node: TS.TypeNode,
  ): TypeRef {
    const F = this.ts.SymbolFlags;
    if (symbol.flags & F.TypeParameter) {
      return env.get(symbol) ?? { k: 'json', why: `type parameter ${symbol.name}` };
    }
    const args = typeArguments ?? [];
    if (this.isLib(symbol)) {
      const name = symbol.name;
      if ((name === 'Array' || name === 'ReadonlyArray') && args.length === 1) {
        return { k: 'array', of: this.lowerNode(args[0]!, env, `${hint}.item`) };
      }
      if ((name === 'Promise' || name === 'PromiseLike') && args.length === 1) {
        return this.lowerNode(args[0]!, env, hint);
      }
      if (name === 'Record' && args.length === 2) {
        const key = this.lowerNode(args[0]!, env, hint);
        if (key.k === 'string') return { k: 'map', of: this.lowerNode(args[1]!, env, `${hint}.value`) };
      }
      if (symbol.flags & (F.TypeAlias | F.Interface) && isUtility(name)) return this.viaChecker(node, env, hint);
      if (name === 'Date' && args.length === 0) return { k: 'date', loc: locOf(node) };
      return { k: 'unsupported', what: `lib:${name}`, text: clip(node.getText()), loc: locOf(node) };
    }
    if (!(symbol.flags & (F.TypeAlias | F.Interface | F.Class | F.Enum | F.EnumMember))) {
      return { k: 'unsupported', what: 'non-type reference', text: clip(node.getText()), loc: locOf(node) };
    }
    const lowered = args.map((a, i) => this.lowerNode(a, env, `${hint}.arg${i}`));
    let instance: TS.Type | undefined;
    if (symbol.flags & F.TypeAlias && args.length && this.ts.isTypeReferenceNode(node)) {
      this.envs.push(env);
      try {
        instance = this.checker.getTypeFromTypeNode(node);
      } finally {
        this.envs.pop();
      }
    }
    return this.refSymbol(symbol, lowered, node, instance);
  }

  /** Reference a named declaration, lowering it on first use. */
  refSymbol(symbol: TS.Symbol, args: TypeRef[], site?: TS.Node, instance?: TS.Type): TypeRef {
    const ts = this.ts;
    const F = ts.SymbolFlags;
    if (symbol.flags & F.EnumMember) {
      const decl = symbol.valueDeclaration as TS.EnumMember | undefined;
      const value = decl ? this.checker.getConstantValue(decl) : undefined;
      if (value === undefined) return { k: 'unsupported', what: 'enum member', text: symbol.name };
      return { k: 'lit', v: value };
    }
    const id = this.defId(symbol, args);
    if (this.defs.has(id)) return { k: 'ref', id };
    const decls = symbol.declarations ?? [];
    const first = decls[0];
    if (!first) return { k: 'unsupported', what: 'undeclared', text: symbol.name };
    const def: Def = {
      id,
      name: this.displayName(symbol, args),
      loc: locOf(namedRange(ts, first)),
      ...this.docOf(symbol),
      body: { k: 'alias', of: { k: 'never' } },
    };
    this.defs.set(id, def);
    if (this.depth > MAX_DEPTH) {
      def.body = { k: 'alias', of: { k: 'unsupported', what: 'nesting too deep', text: def.name, loc: def.loc } };
      return { k: 'ref', id };
    }
    this.depth += 1;
    try {
      def.body = this.lowerDeclaration(symbol, decls, args, def.name, instance);
    } finally {
      this.depth -= 1;
    }
    void site;
    return { k: 'ref', id };
  }

  private bind(params: readonly TS.TypeParameterDeclaration[] | undefined, args: TypeRef[], outer: Env): Env {
    const env: Env = new Map(outer);
    (params ?? []).forEach((p, i) => {
      const symbol = this.checker.getSymbolAtLocation(p.name);
      if (!symbol) return;
      const value = args[i] ?? (p.default ? this.lowerNode(p.default, env, p.name.text) : undefined);
      env.set(symbol, value ?? { k: 'json', why: `type parameter ${p.name.text}` });
    });
    return env;
  }

  private lowerDeclaration(
    symbol: TS.Symbol,
    decls: readonly TS.Declaration[],
    args: TypeRef[],
    name: string,
    instance: TS.Type | undefined,
  ): DefBody {
    const ts = this.ts;
    const alias = decls.find(ts.isTypeAliasDeclaration);
    if (alias) {
      const env = this.bind(alias.typeParameters, args, new Map());
      if (ts.isTypeLiteralNode(alias.type)) return this.objectBody(alias.type.members, [], env, name);
      let of: TypeRef;
      if (instance && !modelled(ts, alias.type)) {
        // A generic alias over a type operator: lower the instantiated type.
        this.envs.push(env);
        try {
          of = this.lowerType(instance, name, alias.type, true);
        } finally {
          this.envs.pop();
        }
      } else {
        this.topAlias = this.defId(symbol, args);
        try {
          of = this.lowerNode(alias.type, env, name);
        } finally {
          this.topAlias = undefined;
        }
      }
      // An alias of an unnamed object is that object.
      if (of.k === 'ref' && (of.id.startsWith('~') || of.id.includes('#~'))) {
        const inner = this.defs.get(of.id);
        if (inner && inner.name === name && inner.body.k === 'object') {
          this.defs.delete(of.id);
          return inner.body;
        }
      }
      return { k: 'alias', of };
    }
    const interfaces = decls.filter(ts.isInterfaceDeclaration);
    if (interfaces.length) {
      const env = this.bind(interfaces[0]!.typeParameters, args, new Map());
      const heritage = interfaces.flatMap((d) => (d.heritageClauses ?? []).flatMap((h) => [...h.types]));
      return this.objectBody(
        interfaces.flatMap((d) => [...d.members]),
        heritage,
        env,
        name,
      );
    }
    const enumDecl = decls.find(ts.isEnumDeclaration);
    if (enumDecl) {
      const members: { name: string; value: string | number; loc: Loc }[] = [];
      for (const d of decls.filter(ts.isEnumDeclaration)) {
        for (const m of d.members) {
          const value = this.checker.getConstantValue(m);
          members.push({ name: m.name.getText(), value: value ?? m.name.getText(), loc: locOf(m) });
        }
      }
      return { k: 'enum', members };
    }
    const cls = decls.find(ts.isClassDeclaration);
    if (cls) return this.classBody(symbol, cls, args, name);
    return { k: 'alias', of: { k: 'unsupported', what: 'declaration kind', text: name, loc: locOf(decls[0]!) } };
  }

  private memberName(name: TS.PropertyName | undefined): string | undefined {
    const ts = this.ts;
    if (!name) return undefined;
    if (ts.isIdentifier(name) || ts.isStringLiteral(name) || ts.isNumericLiteral(name)) return name.text;
    return undefined;
  }

  private field(member: TS.PropertySignature | TS.PropertyDeclaration | TS.ParameterDeclaration | TS.GetAccessorDeclaration, env: Env, owner: string): Field | UnsupportedMember {
    const name = this.memberName(member.name as TS.PropertyName);
    if (name === undefined) return { name: member.name.getText(), what: 'computed member name', loc: locOf(member) };
    const hint = `${owner}.${name}`;
    let type: TypeRef;
    if (member.type) type = this.lowerNode(member.type, env, hint);
    else {
      this.envs.push(env);
      try {
        type = this.lowerType(this.checker.getTypeAtLocation(member), hint, member);
      } finally {
        this.envs.pop();
      }
    }
    const stripped = this.stripUndefined(type);
    const symbol = this.checker.getSymbolAtLocation(member.name);
    return {
      name,
      optional: Boolean((member as TS.PropertySignature).questionToken) || stripped.had,
      type: stripped.type,
      loc: locOf(member),
      ...this.docOf(symbol),
    };
  }

  private objectBody(
    members: readonly TS.TypeElement[],
    heritage: readonly TS.ExpressionWithTypeArguments[],
    env: Env,
    owner: string,
  ): DefBody {
    const ts = this.ts;
    const fields: Field[] = [];
    const unsupported: UnsupportedMember[] = [];
    let index: TypeRef | undefined;
    const put = (field: Field): void => {
      const at = fields.findIndex((f) => f.name === field.name);
      if (at >= 0) fields[at] = field;
      else fields.push(field);
    };
    for (const base of heritage) {
      const ref = this.lowerNode(base, env, owner);
      const inherited = this.fieldsOf(ref);
      if (!inherited) {
        unsupported.push({ name: base.getText(), what: 'base type is not an object', loc: locOf(base) });
        continue;
      }
      for (const f of inherited.fields) put({ ...f, from: f.from ?? (ref.k === 'ref' ? ref.id : undefined) });
      if (inherited.index) index = inherited.index;
    }
    for (const member of members) {
      if (ts.isPropertySignature(member)) {
        const f = this.field(member, env, owner);
        if ('what' in f) unsupported.push(f);
        else put(f);
      } else if (ts.isIndexSignatureDeclaration(member)) {
        const key = member.parameters[0]?.type;
        if (key && key.kind === ts.SyntaxKind.StringKeyword) index = this.lowerNode(member.type, env, `${owner}.value`);
        else unsupported.push({ name: member.getText(), what: 'non-string index signature', loc: locOf(member) });
      } else {
        const what = ts.isMethodSignature(member) ? 'method' : ts.isCallSignatureDeclaration(member) ? 'call signature' : 'member kind';
        unsupported.push({ name: member.name?.getText() ?? clip(member.getText()), what, loc: locOf(member) });
      }
    }
    const body: DefBody = { k: 'object', fields, unsupported };
    if (index) body.index = index;
    return body;
  }

  /** Fields of an object-like type, following aliases. */
  fieldsOf(t: TypeRef): { fields: Field[]; index?: TypeRef } | undefined {
    if (t.k === 'ref') {
      const def = this.defs.get(t.id);
      if (!def) return undefined;
      if (def.body.k === 'object') return def.body.index ? { fields: def.body.fields, index: def.body.index } : { fields: def.body.fields };
      if (def.body.k === 'class') return { fields: def.body.fields };
      if (def.body.k === 'alias') return this.fieldsOf(def.body.of);
      return undefined;
    }
    if (t.k === 'intersection') {
      const fields: Field[] = [];
      let index: TypeRef | undefined;
      for (const part of t.of) {
        const got = this.fieldsOf(part);
        if (!got) return undefined;
        for (const f of got.fields) {
          const at = fields.findIndex((x) => x.name === f.name);
          if (at >= 0) fields[at] = f;
          else fields.push(f);
        }
        if (got.index) index = got.index;
      }
      return index ? { fields, index } : { fields };
    }
    return undefined;
  }

  private anonymousObject(node: TS.TypeLiteralNode, env: Env, hint: string): TypeRef {
    const loc = locOf(node);
    const envKey = [...env.values()].map(typeKey).join(',');
    const id = `${loc.file}#~${loc.start}${envKey ? `<${envKey}>` : ''}`;
    if (!this.defs.has(id)) {
      const def: Def = { id, name: hint, loc, body: { k: 'alias', of: { k: 'never' } } };
      this.defs.set(id, def);
      def.body = this.objectBody(node.members, [], env, hint);
    }
    return { k: 'ref', id };
  }

  private classBody(symbol: TS.Symbol, cls: TS.ClassDeclaration, args: TypeRef[], name: string): DefBody {
    const ts = this.ts;
    const env = this.bind(cls.typeParameters, args, new Map());
    const fields: Field[] = [];
    const unsupported: UnsupportedMember[] = [];
    const lineage: string[] = [symbol.name];
    let stream: TypeRef | undefined;
    const put = (field: Field): void => {
      const at = fields.findIndex((f) => f.name === field.name);
      if (at >= 0) fields[at] = field;
      else fields.push(field);
    };
    for (const clause of cls.heritageClauses ?? []) {
      if (clause.token !== ts.SyntaxKind.ExtendsKeyword) continue;
      for (const base of clause.types) {
        const ref = this.lowerNode(base, env, name);
        if (ref.k !== 'ref') {
          lineage.push(base.expression.getText());
          continue;
        }
        const def = this.defs.get(ref.id);
        if (def?.body.k === 'class') {
          lineage.push(...def.body.lineage);
          for (const f of def.body.fields) put({ ...f, from: f.from ?? ref.id });
          if (def.body.stream) stream = def.body.stream;
        }
      }
    }
    const hidden = (m: TS.Node): boolean => {
      const flags = ts.getCombinedModifierFlags(m as TS.Declaration);
      return Boolean(flags & (ts.ModifierFlags.Private | ts.ModifierFlags.Protected | ts.ModifierFlags.Static));
    };
    for (const member of cls.members) {
      if (ts.isConstructorDeclaration(member)) {
        for (const p of member.parameters) {
          if (ts.isParameterPropertyDeclaration(p, member) && !hidden(p)) {
            const f = this.field(p, env, name);
            if (!('what' in f)) put(f);
          }
        }
        continue;
      }
      if (hidden(member)) continue;
      if (member.name && ts.isPrivateIdentifier(member.name)) continue;
      if (ts.isPropertyDeclaration(member) || ts.isGetAccessorDeclaration(member)) {
        const f = this.field(member, env, name);
        if ('what' in f) unsupported.push(f);
        else if (f.type.k === 'unsupported' && f.type.what === 'function') unsupported.push({ name: f.name, what: 'method', loc: f.loc });
        else put(f);
      } else if (ts.isMethodDeclaration(member)) {
        const text = member.name.getText();
        if (text === '[Symbol.asyncIterator]') stream = this.iteratorItem(member, env, name);
        else unsupported.push({ name: text, what: 'method', loc: locOf(member.name) });
      }
    }
    const body: DefBody = { k: 'class', fields, unsupported, lineage };
    if (stream) body.stream = stream;
    return body;
  }

  private iteratorItem(member: TS.MethodDeclaration, env: Env, name: string): TypeRef {
    const hint = `${name}.item`;
    if (member.type && this.ts.isTypeReferenceNode(member.type) && member.type.typeArguments?.length) {
      return this.lowerNode(member.type.typeArguments[0]!, env, hint);
    }
    const signature = this.checker.getSignatureFromDeclaration(member);
    const returned = signature ? this.checker.getReturnTypeOfSignature(signature) : undefined;
    const item = returned ? this.checker.getTypeArguments(returned as TS.TypeReference)[0] : undefined;
    if (!item) return { k: 'unsupported', what: 'iterator item', text: clip(member.getText()), loc: locOf(member) };
    this.envs.push(env);
    try {
      return this.lowerType(item, hint, member);
    } finally {
      this.envs.pop();
    }
  }

  // ---- structural walk -------------------------------------------------

  /** Lower a checker type. Used where no declaration syntax describes it. */
  lowerType(type: TS.Type, hint: string, site?: TS.Node, skipAlias = false): TypeRef {
    const ts = this.ts;
    const T = ts.TypeFlags;
    const flags = type.flags;
    if (flags & T.Any) return { k: 'json', why: 'any' };
    if (flags & T.Unknown) return { k: 'json', why: 'unknown' };
    if (flags & T.Null) return { k: 'null' };
    if (flags & (T.Undefined | T.Void)) return { k: 'undefined' };
    if (flags & T.Never) return { k: 'never' };
    if (flags & T.BooleanLiteral) return { k: 'lit', v: this.checker.typeToString(type) === 'true' };
    if (flags & T.StringLiteral) return { k: 'lit', v: (type as TS.StringLiteralType).value };
    if (flags & T.NumberLiteral) return { k: 'lit', v: (type as TS.NumberLiteralType).value };
    if (flags & T.String) return { k: 'string' };
    if (flags & T.Number) return { k: 'number' };
    if (flags & T.Boolean) return { k: 'boolean' };
    if (flags & (T.TemplateLiteral | T.StringMapping)) return { k: 'string' };
    const loc = site ? locOf(site) : undefined;
    const fail = (what: string): TypeRef => {
      const out: TypeRef = { k: 'unsupported', what, text: clip(this.checker.typeToString(type)) };
      if (loc) out.loc = loc;
      return out;
    };
    if (flags & T.TypeParameter) {
      for (let i = this.envs.length - 1; i >= 0; i -= 1) {
        const bound = type.symbol ? this.envs[i]!.get(type.symbol) : undefined;
        if (bound) return bound;
      }
      return { k: 'json', why: `type parameter ${type.symbol?.name ?? '?'}` };
    }
    if (this.depth > MAX_DEPTH) return fail('nesting too deep');
    this.depth += 1;
    try {
      if (!skipAlias && type.aliasSymbol && !this.isLib(type.aliasSymbol)) {
        const args = (type.aliasTypeArguments ?? []).map((a, i) => this.lowerType(a, `${hint}.arg${i}`, site));
        if (this.topAlias !== undefined && this.defId(type.aliasSymbol, args) === this.topAlias) this.topAlias = undefined;
        else return this.refSymbol(type.aliasSymbol, args, site, type);
      }
      if (flags & T.Union) {
        return this.union((type as TS.UnionType).types.map((m, i) => this.lowerType(m, `${hint}.variant${i}`, site)));
      }
      if (flags & T.Intersection) {
        const parts = (type as TS.IntersectionType).types;
        if (parts.length === 2 && parts.some((p) => p.flags & T.String) && parts.some((p) => this.isEmptyObject(p))) {
          return { k: 'string', open: true };
        }
        return { k: 'intersection', of: parts.map((m, i) => this.lowerType(m, `${hint}.part${i}`, site)) };
      }
      if (flags & T.Object) return this.lowerObjectType(type as TS.ObjectType, hint, site, fail);
      if (flags & (T.BigInt | T.BigIntLiteral)) return fail('bigint');
      if (flags & (T.ESSymbol | T.UniqueESSymbol)) return fail('symbol');
      return fail('unevaluated type');
    } finally {
      this.depth -= 1;
    }
  }

  private isEmptyObject(type: TS.Type): boolean {
    return Boolean(type.flags & this.ts.TypeFlags.Object) && this.checker.getPropertiesOfType(type).length === 0 && !this.checker.getIndexInfosOfType(type).length;
  }

  private lowerObjectType(type: TS.ObjectType, hint: string, site: TS.Node | undefined, fail: (what: string) => TypeRef): TypeRef {
    const ts = this.ts;
    const checker = this.checker;
    if (checker.isTupleType(type)) {
      return { k: 'tuple', of: checker.getTypeArguments(type as TS.TypeReference).map((m, i) => this.lowerType(m, `${hint}.${i}`, site)) };
    }
    if (checker.isArrayType(type)) {
      const item = checker.getTypeArguments(type as TS.TypeReference)[0];
      return { k: 'array', of: item ? this.lowerType(item, `${hint}.item`, site) : { k: 'json', why: 'any' } };
    }
    const symbol = type.symbol;
    const F = ts.SymbolFlags;
    if (symbol && symbol.flags & (F.Interface | F.Class) && !(symbol.flags & F.TypeLiteral)) {
      if (this.isLib(symbol)) {
        if (symbol.name === 'Promise' || symbol.name === 'PromiseLike') {
          const item = checker.getTypeArguments(type as TS.TypeReference)[0];
          if (item) return this.lowerType(item, hint, site);
        }
        return fail(`lib:${symbol.name}`);
      }
      const args = checker.getTypeArguments(type as TS.TypeReference).map((a, i) => this.lowerType(a, `${hint}.arg${i}`, site));
      const declared = (symbol.declarations ?? []).find((d) => ts.isInterfaceDeclaration(d) || ts.isClassDeclaration(d)) as
        | TS.InterfaceDeclaration
        | TS.ClassDeclaration
        | undefined;
      const arity = declared?.typeParameters?.length ?? 0;
      return this.refSymbol(symbol, args.slice(0, arity), site);
    }
    if (checker.getSignaturesOfType(type, ts.SignatureKind.Call).length || checker.getSignaturesOfType(type, ts.SignatureKind.Construct).length) {
      return fail('function');
    }
    // Anonymous: a type literal, or the result of a mapped or utility type.
    const text = checker.typeToString(type, undefined, ts.TypeFormatFlags.NoTruncation);
    const literal = symbol?.declarations?.find(ts.isTypeLiteralNode);
    const id = literal && !this.envs.some((e) => e.size) ? `${locOf(literal).file}#~${locOf(literal).start}` : `~${hint}#${hash8(text)}`;
    if (!this.defs.has(id)) {
      const anchor = literal ?? symbol?.declarations?.[0] ?? site;
      const def: Def = {
        id,
        name: hint,
        loc: anchor ? locOf(anchor) : { file: '?', start: 0, end: 0, line: 0, col: 0, endLine: 0, endCol: 0 },
        body: { k: 'alias', of: { k: 'never' } },
      };
      this.defs.set(id, def);
      const fields: Field[] = [];
      const unsupported: UnsupportedMember[] = [];
      for (const prop of checker.getPropertiesOfType(type)) {
        const decl = prop.valueDeclaration ?? prop.declarations?.[0];
        const where = decl ? locOf(decl) : def.loc;
        const propType = site ? checker.getTypeOfSymbolAtLocation(prop, site) : checker.getTypeOfSymbol(prop);
        const lowered = this.stripUndefined(this.lowerType(propType, `${hint}.${prop.name}`, decl ?? site));
        if (lowered.type.k === 'unsupported' && lowered.type.what === 'function') {
          unsupported.push({ name: prop.name, what: 'method', loc: where });
          continue;
        }
        fields.push({
          name: prop.name,
          optional: Boolean(prop.flags & F.Optional) || lowered.had,
          type: lowered.type,
          loc: where,
          ...this.docOf(prop),
        });
      }
      const body: DefBody = { k: 'object', fields, unsupported };
      const index = checker.getIndexInfoOfType(type, ts.IndexKind.String);
      if (index) body.index = this.lowerType(index.type, `${hint}.value`, site);
      def.body = body;
    }
    return { k: 'ref', id };
  }
}

function clip(text: string): string {
  const one = text.replace(/\s+/g, ' ');
  return one.length > 160 ? `${one.slice(0, 157)}...` : one;
}

const UTILITIES = new Set([
  'Partial',
  'Required',
  'Readonly',
  'Pick',
  'Omit',
  'Exclude',
  'Extract',
  'NonNullable',
  'Record',
  'Awaited',
  'ReturnType',
  'Parameters',
  'InstanceType',
  'Uppercase',
  'Lowercase',
  'Capitalize',
  'Uncapitalize',
]);

function isUtility(name: string): boolean {
  return UTILITIES.has(name);
}

function isOperator(ts: typeof TS, node: TS.TypeNode): boolean {
  return !modelled(ts, node) || node.kind === ts.SyntaxKind.TypeOperator;
}

/** Whether the syntactic walk models this node kind without the checker. */
function modelled(ts: typeof TS, node: TS.TypeNode): boolean {
  const K = ts.SyntaxKind;
  switch (node.kind) {
    case K.ConditionalType:
    case K.MappedType:
    case K.IndexedAccessType:
    case K.TypeQuery:
    case K.TemplateLiteralType:
      return false;
    case K.TypeOperator:
      return (node as TS.TypeOperatorNode).operator === K.ReadonlyKeyword;
    default:
      return true;
  }
}

/** The name of a declaration when it has one, for a tighter range. */
function namedRange(ts: typeof TS, decl: TS.Declaration): TS.Node {
  void ts;
  return decl;
}

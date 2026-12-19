// Facts taken from the SDK source. Every declaration keeps the range it came
// from, so a finding can point at the exact text.

export interface Loc {
  /** Path relative to the SDK root. */
  file: string;
  /** Byte offsets in UTF-16 code units, as the compiler reports them. */
  start: number;
  end: number;
  /** One-based line and column of the start and end. */
  line: number;
  col: number;
  endLine: number;
  endCol: number;
}

export type TypeRef =
  | { k: 'string'; open?: boolean }
  | { k: 'number' }
  | { k: 'boolean' }
  | { k: 'null' }
  | { k: 'undefined' }
  | { k: 'never' }
  | { k: 'lit'; v: string | number | boolean }
  | { k: 'json'; why: string }
  | { k: 'array'; of: TypeRef }
  | { k: 'tuple'; of: TypeRef[] }
  | { k: 'map'; of: TypeRef }
  | { k: 'union'; of: TypeRef[] }
  | { k: 'intersection'; of: TypeRef[] }
  | { k: 'nullable'; of: TypeRef }
  | { k: 'ref'; id: string }
  /** A JavaScript `Date`: an instant, written as `toISOString` writes it. */
  | { k: 'date'; loc?: Loc }
  | { k: 'unsupported'; what: string; text: string; loc?: Loc };

export interface Field {
  name: string;
  optional: boolean;
  type: TypeRef;
  loc: Loc;
  doc?: string;
  deprecated?: string;
  /** Definition the member was inherited from. */
  from?: string;
}

export interface UnsupportedMember {
  name: string;
  what: string;
  loc: Loc;
}

export type DefBody =
  | { k: 'object'; fields: Field[]; index?: TypeRef; unsupported: UnsupportedMember[] }
  | { k: 'alias'; of: TypeRef }
  | { k: 'enum'; members: { name: string; value: string | number; loc: Loc }[] }
  | {
      k: 'class';
      fields: Field[];
      unsupported: UnsupportedMember[];
      /** Item type when instances are async iterable. */
      stream?: TypeRef;
      /** Names of the class and its ancestors, nearest first. */
      lineage: string[];
    };

export interface Def {
  id: string;
  /** Qualified TypeScript name, with type arguments when instantiated. */
  name: string;
  loc: Loc;
  doc?: string;
  deprecated?: string;
  body: DefBody;
}

export interface Param {
  name: string;
  optional: boolean;
  rest: boolean;
  type: TypeRef;
  loc: Loc;
}

export interface CallFact {
  /** Text of the callee expression. */
  callee: string;
  loc: Loc;
  /** Where the callee is declared, when the checker resolves it. */
  target?: Loc;
  targetName?: string;
}

export interface LiteralFact {
  text: string;
  loc: Loc;
}

export interface Operation {
  /** Accessor chain from the client plus an overload index, e.g. messages.create#0. */
  id: string;
  path: string[];
  owner: string;
  method: string;
  overload: number;
  overloads: number;
  loc: Loc;
  /** The implementation body shared by all overloads. */
  body?: Loc;
  params: Param[];
  returns: TypeRef;
  awaited: TypeRef;
  doc?: string;
  deprecated?: string;
  throws: string[];
  /** Other accessor chains that reach the same method. */
  aliases: string[][];
  /** Whether the method is declared on the owner or inherited from a base. */
  inherited?: string;
  calls: CallFact[];
  literals: LiteralFact[];
  /** Parameter property paths the body reads by name. */
  touched: string[];
}

export interface ExportFact {
  name: string;
  kind: 'class' | 'function' | 'const' | 'type' | 'interface' | 'enum' | 'namespace' | 'other';
  loc: Loc;
  /** Definition id for type-like exports. */
  def?: string;
  doc?: string;
  deprecated?: string;
}

export interface ClientFact {
  name: string;
  loc: Loc;
  constructorParams: Param[];
  /** Non-method public members of the client and its resources. */
  properties: { path: string[]; type: TypeRef; loc: Loc; note?: string }[];
}

export interface Inventory {
  client: ClientFact;
  operations: Operation[];
  defs: Record<string, Def>;
  exports: ExportFact[];
  /** Compiler diagnostics that touch the public surface are kept as evidence. */
  diagnostics: { file: string; line: number; code: number; message: string }[];
}

export function typeKey(t: TypeRef): string {
  switch (t.k) {
    case 'lit':
      return `lit:${JSON.stringify(t.v)}`;
    case 'array':
    case 'map':
    case 'nullable':
      return `${t.k}<${typeKey(t.of)}>`;
    case 'tuple':
    case 'union':
    case 'intersection':
      return `${t.k}<${t.of.map(typeKey).join(',')}>`;
    case 'ref':
      return `ref:${t.id}`;
    case 'json':
      return 'json';
    case 'date':
      return 'date';
    case 'unsupported':
      return `unsupported:${t.what}`;
    case 'string':
      return t.open ? 'string+' : 'string';
    default:
      return t.k;
  }
}

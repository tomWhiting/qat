// What reconciliation of the SDK with the API specification produces. The
// emitter and the findings report read this; spec.ts and reconcile.ts write it.

import type { Json } from './exemplar.ts';

/** RFC 6901 pointer into the specification document, e.g. /components/schemas/Message. */
export type Pointer = string;

export interface SpecParam {
  name: string;
  in: 'path' | 'query' | 'header' | 'cookie';
  required: boolean;
  pointer: Pointer;
  /** Pointer of the parameter's schema, when it has one. */
  schema?: Pointer;
  deprecated: boolean;
}

export interface SpecResponse {
  /** Status code or range as written: "200", "4XX", "default". */
  status: string;
  pointer: Pointer;
  /** Media type to schema pointer. A media type with no schema maps to ''. */
  content: Record<string, Pointer>;
  headers: string[];
}

export interface SpecOp {
  /** METHOD and path exactly as the document keys them, e.g. "POST /v1/messages?beta=true". */
  id: string;
  method: string;
  /** Path key as written, including any query suffix the document uses. */
  path: string;
  pointer: Pointer;
  operationId?: string;
  summary?: string;
  deprecated: boolean;
  params: SpecParam[];
  body?: { required: boolean; pointer: Pointer; content: Record<string, Pointer> };
  responses: SpecResponse[];
}

export interface Constraint {
  /** Keyword as written: minLength, maximum, pattern, format, default, minItems, and so on. */
  keyword: string;
  value: Json;
  pointer: Pointer;
}

export interface FieldJoin {
  /** Schema property pointers this SDK member was matched with. */
  spec: Pointer[];
  /** True when every matched schema types the member as an integer. */
  integer: boolean;
  constraints: Constraint[];
}

export interface DefJoin {
  /** Schema pointers this SDK definition was matched with. */
  schemas: Pointer[];
  fields: Record<string, FieldJoin>;
  /** Constraints on the definition itself rather than a member. */
  constraints: Constraint[];
}

export type DisagreementKind =
  | 'member-missing-in-sdk'
  | 'member-missing-in-spec'
  | 'optionality'
  | 'nullability'
  | 'type'
  | 'literal-missing-in-sdk'
  | 'literal-missing-in-spec'
  | 'variant-missing-in-sdk'
  | 'variant-missing-in-spec'
  | 'parameter-missing-in-sdk'
  | 'parameter-missing-in-spec'
  | 'method'
  | 'other';

export interface Disagreement {
  kind: DisagreementKind;
  /** SDK side: definition id and member, or operation id. */
  sdk?: { def?: string; field?: string; op?: string };
  /** Specification side. */
  spec?: Pointer;
  detail: string;
}

export type SpecItemKind = 'operation' | 'parameter' | 'request-body' | 'response' | 'schema' | 'property' | 'variant' | 'literal' | 'constraint';

export interface SpecItem {
  kind: SpecItemKind;
  pointer: Pointer;
  /** Short label for reports. */
  label: string;
  /** What on the SDK side it was matched with, when anything. */
  matched?: { def?: string; field?: string; op?: string; source?: string[] };
}

export interface OpJoin {
  /** The matched specification operation id. */
  spec?: string;
  /** Operations with the same method and path shape that were considered. */
  candidates: string[];
  why?: string;
  /** SDK input source (argument index then member) to the specification parameter it feeds. */
  params: { source: string[]; pointer: Pointer }[];
}

export interface Reconciled {
  document: { title: string; version: string; openapi: string; servers: string[] };
  specOps: SpecOp[];
  /** Keyed by SDK operation id. Only operations with an observed request appear. */
  ops: Record<string, OpJoin>;
  /** Specification operation ids no SDK operation matched. */
  unmatchedSpecOps: string[];
  /** Keyed by SDK definition id. */
  joins: Record<string, DefJoin>;
  disagreements: Disagreement[];
  /** Every operation, parameter, body, response, schema, property, variant, literal and constraint in the document. */
  items: SpecItem[];
}

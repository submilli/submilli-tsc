// result: b[object Object] / bError: a / eError: a / functionfunctionfunction
// A call or a test of a member some values of a union hold as a field and
// others inherit from `Object.prototype` or `Error.prototype`. INT-131
// (D-248, D-353).

function inherited(x: { a: number } | { a: string; toString: (k?: number) => string }): string { return x.toString(); }
function inheritedRuns(): string { return inherited({ a: "", toString: () => "b" }) + inherited({ a: 1 }); }

function errors(x: Error | { toString: (k?: number) => string }): string { return x.toString(); }
function errorsRuns(): string { return errors({ toString: () => "b" }) + errors(new Error("a")); }

class OptionalE extends Error { toString?(): string { return "e"; } }
function optional(u: OptionalE | Error): unknown { return u.toString?.(); }
function optionalRuns(): string { return String(optional(new OptionalE("q"))) + optional(new Error("a")); }

function tested(x: Error | { toString?: () => string }): string { return typeof x.toString; }
function testedRuns(): string { return tested({ toString: () => "o" }) + tested(new Error("m")) + tested({}); }

function main(): string {
  return [
    inheritedRuns(), errorsRuns(), optionalRuns(), testedRuns(),
  ].join(" / ");
}

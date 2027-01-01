// result: 0
// A member named by a key of several names (INT-080, I-270): of a name of
// the global scope, the member the key's value names, read as its property
// access is (narrowed by the checker at a generic key's bound in a call,
// held and narrowed; a value and a constant of the built-in's interface);
// of a built-in's value, tested only.
let log = "";
function logged(): string { return log; }
function key<T extends string>(k: T): T { log += k; return k; }
function pick(b: boolean): "abs" | "sign" { return b ? "abs" : "sign"; }
function g(k: "isInteger" | "isFinite"): boolean { return Number[k](2.5); }
function h<K extends "abs" | "max">(k: K): number { return Math[k](-3); }
function s(m: Set<number>, k: "size" | "has"): string { return typeof m[k]; }
function t(m: Map<string, number>, k: "get" | "has"): string { return typeof m[k]; }
function r(x: RegExp, k: "test" | "source"): string { return typeof x[k]; }
function j(k: "stringify" | "parse"): string { return typeof JSON[k]; }
function gk<K extends "isInteger" | "isFinite">(key: K): boolean { return Number[key](1.5); }
function go<K extends "isNaN" | "isInteger">(key: K): boolean | undefined { return Number[key]?.(1); }
function gc<K extends "isInteger" | "isFinite">(key: K): unknown { return (Number[key] as (y: number) => unknown)(2); }
function pi(k: "PI" | "E"): number { return Math[k]; }
function cn(k: "MAX_SAFE_INTEGER" | "isInteger"): string { return typeof Number[k]; }
function cv(k: "MAX_SAFE_INTEGER" | "EPSILON"): number { return Number[k]; }
function main(): number {
  if (g("isInteger") !== false || g("isFinite") !== true) return 1;
  if (h("abs") !== 3 || h("max") !== -3) return 2;
  if (s(new Set([1]), "size") !== "number" || s(new Set([1]), "has") !== "function") return 3;
  if (t(new Map(), "get") !== "function") return 4;
  if (r(/a/, "test") !== "function" || r(/a/, "source") !== "string") return 5;
  if (Math[key(pick(false))](-4) !== -1) return 6;
  if (logged() !== "sign") return 7;
  if (j("parse") !== "function") return 8;
  const f = Math[pick(true)];
  if (f(-9) !== 9) return 9;
  if (gk("isInteger") !== false || gk("isFinite") !== true) return 10;
  if (go("isNaN") !== false || go("isInteger") !== true) return 11;
  if (gc("isInteger") !== true) return 12;
  if (Math.round(pi("PI")) !== 3 || Math.round(pi("E")) !== 3) return 13;
  if (cn("isInteger") !== "function" || cn("MAX_SAFE_INTEGER") !== "number") return 14;
  if (cv("MAX_SAFE_INTEGER") !== 9007199254740991) return 15;
  return 0;
}

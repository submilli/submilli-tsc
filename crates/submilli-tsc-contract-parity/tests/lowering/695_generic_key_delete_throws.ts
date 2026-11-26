// throws: TypeError: true
// A failing run after a `delete` by a key of a type parameter (INT-080,
// I-365).
class P { a?: number = 1; b?: string = "s"; }
function d<K extends "a" | "b">(p: P, k: K): boolean { return delete p[k]; }
function main(): number { throw new TypeError(String(d(new P(), "b"))); }

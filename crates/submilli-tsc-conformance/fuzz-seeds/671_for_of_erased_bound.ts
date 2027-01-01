// result: 3|3|cba
// A `for…of` over a generic value whose bound the contract keeps in the
// erased slot too (`Readonly<T>` of a `T extends Set<number>`, of a `Map`,
// `Required<T>` of a string; INT-072, D-455): iterated by its own iterator.
function set<T extends Set<number>>(o: Readonly<T>): number { let n = 0; for (const x of o) n += x; return n; }
function map<T extends Map<string, number>>(o: Readonly<T>): number { let n = 0; for (const [, v] of o) n += v; return n; }
function chars<T extends string>(o: Required<T>): string { let n = ""; for (const c of o) n = c + n; return n; }
function main(): string {
  return [set(new Set([1, 2])), map(new Map([["a", 1], ["b", 2]])), chars("abc")].join("|");
}

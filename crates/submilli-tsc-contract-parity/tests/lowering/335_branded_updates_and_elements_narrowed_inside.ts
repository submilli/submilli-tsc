// result: 0
// Updates of a branded bigint beside a number, of a name and a field
// (`maybeTypeOfKind` reads a branded bigint as a bigint), and compound
// assignments and updates of elements the flow walk narrowed inside the
// indexed access, a tuple's by a literal key and an object's by a key of
// literals (INT-034, review round 1).
type B = bigint & { __b?: 1 };
function mk(): B { return 1n; }
function f(x: B | number): number { x++; return x === 2n ? 0 : 1; }
type O = { p: B | number };
function g(o: O): number { const r = o.p++; return r === 1n && o.p === 2n ? 0 : 1; }
function h(t: [number | undefined, string]): number { if (t[0] !== undefined) { t[0] += 1; t[0]++; } return t[0] ?? -1; }
type P = { a?: number; b?: number };
function k(o: P, key: "a" | "b"): number { if (o[key] !== undefined) { o[key] += 1; } return o.a ?? 0; }
function main(): number { return f(mk()) + g({ p: mk() }) + (h([1, "s"]) === 3 ? 0 : 1) + (k({ a: 1 }, "a") === 2 ? 0 : 1); }

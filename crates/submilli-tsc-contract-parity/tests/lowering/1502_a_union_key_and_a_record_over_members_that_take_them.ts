// result: {"age":2,"name":"a"}|{"age":1,"name":"z"}|{"a":1,"b":5,"c":"x"}|{"age":9,"name":"q"}|{"age":1,"name":"q"}|{"age":4,"name":"a"}|{"a":7,"b":2}|{"age":1,"name":"k"}|{"id":"r","n":1}|1|{"age":1,"name":"a","zz":3}
// The forms that rows `computed-key-of-a-union` (O-1137) and
// `record-spread-over-member` (O-1138; PRF-472) leave: a key of a type
// parameter with its member's value, a value that each named member takes, one
// that the same key reads, a test of the key, a record over members of its
// values, over a part of the members' type, first, and at a place that takes
// each of its values.
type S = { name: string; age: number };
function set<K extends keyof S>(s: S, k: K, v: S[K]): S {
  return { ...s, [k]: v };
}
function each(s: { a: number; b: number; c: string }, k: "a" | "b", v: number): { a: number; b: number; c: string } {
  return { ...s, [k]: v };
}
function copied(s: S, o: Partial<S>): S {
  let out = s;
  for (const k of ["name", "age"] as const) {
    const v = o[k];
    if (v !== undefined) {
      out = { ...out, [k]: v };
    }
  }
  return out;
}
function tested(s: S, k: "name" | "age", v: number): S {
  return k === "name" ? s : { ...s, [k]: v };
}
function counts(s: { a: number; b: number }, r: Record<string, number>): { a: number; b: number } {
  return { ...s, ...r };
}
function part(s: S, r: Partial<S>): S {
  return { ...s, ...r };
}
function body(r: Record<string, unknown>): Record<string, unknown> {
  return { id: 1, ...r };
}
function first(r: Record<string, string>, s: { id: number }): number {
  return { ...r, ...s }.id;
}
function main(): string {
  const s: S = { age: 1, name: "a" };
  const open: Record<string, unknown> = { ...s, ...{ zz: 3 } };
  return [
    JSON.stringify(set(s, "age", 2)),
    JSON.stringify(set(s, "name", "z")),
    JSON.stringify(each({ a: 1, b: 2, c: "x" }, "b", 5)),
    JSON.stringify(copied(s, { age: 9, name: "q" })),
    JSON.stringify(copied(s, { name: "q" })),
    JSON.stringify(tested(s, "age", 4)),
    JSON.stringify(counts({ a: 1, b: 2 }, { a: 7 })),
    JSON.stringify(part(s, { name: "k" })),
    JSON.stringify(body({ id: "r", n: 1 })),
    String(first({ id: "x" }, { id: 1 })),
    JSON.stringify(open),
  ].join("|");
}

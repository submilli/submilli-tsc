// result: {"age":1,"name":"b"}|{"age":2,"name":"a"}|string|{"a":5,"b":2}|{"id":"x"}|z|{"a":"s","item_1":3}|{"id":"y"}{"id":1,"k":"y"}
// The forms that row `computed-key-over-member` (O-993, PRF-397) leaves: the
// repairs of its error (a key of the members' names with its member's type, a
// test of the key, a type that takes every value), a value that each member
// takes, a member written again after the key, a member that a test of the key
// leaves out, and a key that names none.
type S = { name?: string; age?: number };
function upd<K extends keyof S>(s: S, field: K, value: S[K]): S {
  return { ...s, [field]: value };
}
function tested(s: S, field: string, value: string): S {
  return field === "name" ? { ...s, [field]: value } : s;
}
function counts(s: { a: number; b: number }, k: string, v: number): { a: number; b: number } {
  return { ...s, [k]: v };
}
function body(k: string, v: string): Record<string, unknown> {
  return { id: 1, [k]: v };
}
function again(s: { b: string }, k: string): string {
  return { ...s, [k]: 1, b: "z" }.b;
}
function item(s: { a: string }, i: number): unknown {
  return { ...s, [`item_${i}`]: 3 };
}
function guarded(k: string, v: string): unknown {
  if (k === "id") {
    return { id: v };
  }
  return { id: 1, [k]: v };
}
function main(): string {
  const s: S = { age: 1, name: "a" };
  return [
    JSON.stringify(upd(s, "name", "b")),
    JSON.stringify(upd(s, "age", 2)),
    typeof tested(s, "name", "c").name,
    JSON.stringify(counts({ a: 1, b: 2 }, "a", 5)),
    JSON.stringify(body("id", "x")),
    again({ b: "q" }, "b"),
    JSON.stringify(item({ a: "s" }, 1)),
    JSON.stringify(guarded("id", "y")) + JSON.stringify(guarded("k", "y")),
  ].join("|");
}

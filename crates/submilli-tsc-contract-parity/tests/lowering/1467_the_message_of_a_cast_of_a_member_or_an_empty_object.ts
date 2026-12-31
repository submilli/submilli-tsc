// result: 0
// console: right 3
// console: missing undefined
// console: TypeError: type mismatch: expected { [key: string]: number }, got object at $["n"] (expected number, got string)
// console: right 3
// console: TypeError: type mismatch: expected { [key: string]: number }, got undefined
// console: TypeError: type mismatch: expected { [key: string]: number }, got object at $["n"] (expected number, got string)
// console: right x
// console: missing undefined
// console: TypeError: type mismatch: expected { s?: string }, got object at $["s"] (expected string, got number)
// console: TypeError: type mismatch: expected Reply, got object at $["users"][1]["name"] (expected string, got number)
// A cast of a member of an `unknown` record, with `?? {}` where it may be
// missing (INT-491, D-1893, row `checked-as`): the test is that of the member's
// own cast, and the text of its `TypeError` names the member and both types.
type Reply = { users?: { name?: string }[] };
function counts(w: Record<string, unknown>): string {
  const b = (w["b"] ?? {}) as Record<string, number>;
  return "n" in b ? `right ${b["n"]}` : `missing ${b["n"] ?? "undefined"}`;
}
function present(w: Record<string, unknown>): string {
  const b = w["b"] as Record<string, number>;
  return `right ${b["n"]}`;
}
function text(w: Record<string, unknown>): string {
  const b = (w["b"] ?? {}) as { s?: string };
  return b.s === undefined ? "missing undefined" : `right ${b.s}`;
}
function reply(v: object): string {
  const r = v as Reply;
  return String(r.users?.length);
}
function show(run: () => string): void {
  try {
    console.log(run());
  } catch (error) {
    console.log(`${(error as Error).name}: ${(error as Error).message}`);
  }
}
function main(): number {
  show(() => counts({ b: { n: 3 } }));
  show(() => counts({}));
  show(() => counts({ b: { n: "3" } }));
  show(() => present({ b: { n: 3 } }));
  show(() => present({}));
  show(() => present({ b: { n: "3" } }));
  show(() => text({ b: { s: "x" } }));
  show(() => text({}));
  show(() => text({ b: { s: 7 } }));
  show(() => reply({ users: [{ name: "a" }, { name: 1 }] }));
  return 0;
}

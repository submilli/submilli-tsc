// result: 0
// `delete` of an optional property (INT-035, CD-009): the property is
// removed from the object the receiver holds, whatever made it, so a read
// gives `undefined`, `in`, `Object.hasOwn`, `Object.keys`, a spread and
// `JSON.stringify` leave it out, and the `delete` is `true`; an alias sees
// it, a sibling of the same shape does not, and a write adds it again.
// The receiver is an object literal's value, an interface's, a union's,
// an intersection's, a type parameter's, a `Partial`'s, a parsed value,
// a spread copy and a literal declared at the interface beside one of the
// same shape (SUB-971's evidence; its widened literal type is restated,
// PRF-020).
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
interface Optional {
  p?: number;
  keep: number;
}
function remove(o: Optional): boolean {
  return delete o.p;
}
function removeByKey(o: Optional): boolean {
  return delete o["p"];
}
function absent(o: Optional): boolean {
  return o.p === undefined && !("p" in o) && !Object.hasOwn(o, "p") &&
    Object.keys(o).join(",") === "keep" && JSON.stringify(o) === "{\"keep\":2}" &&
    JSON.stringify({ ...o }) === "{\"keep\":2}";
}
function present(o: Optional, p: number): boolean {
  const keys = Object.keys(o);
  return o.p === p && "p" in o && keys.length === 2 && keys.includes("p") && keys.includes("keep");
}
function isOptional(v: unknown): v is Optional {
  return typeof v === "object" && v !== null && "keep" in v;
}
function generic<T extends { p?: number }>(t: T): boolean {
  return delete t.p;
}
function main(): number {
  // An interface's value; an alias sees the removal, a sibling does not.
  const optional: Optional = { p: 1, keep: 2 };
  const alias = optional;
  const sibling: Optional = { p: 7, keep: 2 };
  check(present(optional, 1), 1);
  check(remove(optional), 2);
  check(absent(optional) && absent(alias), 3);
  check(present(sibling, 7), 4);
  // Again: nothing to remove, still `true`.
  check(remove(optional) && absent(optional), 5);
  // A write adds it again, and a `delete` by a literal key removes it.
  // (The order of the keys is row `sorted-keys`'s, SUB-2168.)
  optional.p = 9;
  check(present(optional, 9), 6);
  check(removeByKey(optional) && absent(optional), 7);
  // A literal beside one of the same shape. (PRF-020, D-933: restated at
  // `Optional`; the literal's own widened type, whose `p` is required, no
  // longer holds at `Optional`'s optional writable `p`.)
  const required: Optional = { p: 1, keep: 2 };
  const other = { p: 1, keep: 2 };
  check(remove(required) && absent(required) && other.p === 1, 8);
  // A parsed value.
  const parsed = JSON.parse("{\"p\":1,\"keep\":2}");
  check(isOptional(parsed) && remove(parsed) && absent(parsed), 9);
  // A spread copy, whose source keeps it.
  const spread = { ...sibling };
  check(remove(spread) && absent(spread) && present(sibling, 7), 10);
  // A literal built without it.
  const missing: Optional = { keep: 2 };
  check(remove(missing) && absent(missing), 11);
  // An object literal's own type, in place.
  const local: { p?: number; keep: number } = { p: 3, keep: 2 };
  const removed = delete local.p;
  check(removed && local.p === undefined && Object.keys(local).join(",") === "keep", 12);
  // A union whose members declare it, one optional.
  const u: { p?: number; keep: number } | { p: number; keep: number; q: string } = { p: 4, keep: 2 };
  check(delete u.p && !("p" in u), 13);
  // An intersection, a type parameter's value, a `Partial`.
  const both: { p?: number } & { keep: number } = { p: 5, keep: 2 };
  check(delete both.p && Object.keys(both).join(",") === "keep", 14);
  const g: Optional = { p: 6, keep: 2 };
  check(generic(g) && absent(g), 15);
  const partial: Partial<Optional> = { p: 8, keep: 2 };
  check(delete partial.p && JSON.stringify(partial) === "{\"keep\":2}", 16);
  return failed;
}

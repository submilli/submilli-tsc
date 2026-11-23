// result: 0
// `for…in` (INT-022, row `for-in`, O-57): the keys of an object (in an
// order the runtime's sorted one agrees with, row `sorted-keys`, 509), as upstream's parser lowers it (the object held
// once, `Object.keys` behind a nullish guard): an object literal's keys,
// a `Record`'s, an array's indices (strings), none of a `Map` (no own
// enumerable property), none of `null` or `undefined`; a head that names
// a variable declared outside the loop, written each pass; a `let` head
// reassigned; a generic object's keys, of TypeScript's type
// `Extract<keyof T, string>`, indexing it; `break` and `continue`; a
// top-level loop.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
let top = "";
for (const k in { p: 1, q: 2 }) top += k;
let log = "";
function held(): { a: number; b: number } {
  log += "o";
  return { a: 1, b: 2 };
}
function describe<T extends object>(t: T): string {
  let out = "";
  for (const k in t) out += k + "=" + String(t[k]) + ";";
  return out;
}
function none(): { q: number } | null {
  return null;
}
function missing(): { q: number } | undefined {
  return undefined;
}
function main(): number {
  check(top === "pq", 1);
  let out = "";
  for (const k in { a: 1, b: 2 }) out += k;
  check(out === "ab", 2);
  const r: Record<string, number> = { x: 1, y: 2 };
  out = "";
  for (let k in r) {
    out += k + r[k];
    k = "z";
  }
  check(out === "x1y2", 3);
  out = "";
  for (const i in [5, 6]) out += i + typeof i;
  check(out === "0string1string", 4);
  out = "";
  for (const k in new Map<string, number>([["a", 1]])) out += k;
  check(out === "", 5);
  out = "";
  for (const k in none()) out += k;
  for (const k in missing()) out += k;
  check(out === "", 6);
  let key = "";
  out = "";
  for (key in { m: 1, n: 2 }) out += key;
  check(out === "mn" && key === "n", 7);
  log = "";
  for (const k in held()) log += k;
  check(log === "oab", 8);
  check(describe({ a: 1, b: "x" }) === "a=1;b=x;", 9);
  out = "";
  for (const k in { a: 1, b: 2, c: 3, d: 4 }) {
    if (k === "b") continue;
    if (k === "d") break;
    out += k;
  }
  check(out === "ac", 10);
  return failed;
}

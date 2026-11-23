// result: 0
// `for…of` (INT-022, D-359) by its `ForOfKind`: by index over an array, a
// tuple, a read-only array, a union of arrays and a regular expression's
// match array (`Array`); by its iterator over a string (by code point), a
// union of string literals, a union of strings and arrays, a `Map`, a
// `Set`, a union of sets and a `Uint8Array` (`Iterable`); an array that
// grows while it is iterated; a `let` head reassigned in the body; a
// closure of each pass's `const`; a head that names a variable declared
// outside the loop, written each pass (a local and a global, left with the
// last value); the iterated value evaluated once; a value of a type
// parameter iterated through its bound; `break` and `continue`; a
// top-level loop; a body that shadows the loop variable.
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
for (const x of ["a", "b"]) top += x;
let last = "";
let log = "";
function source(): number[] {
  log += "s";
  return [1, 2, 3];
}
function sum<T extends number[]>(xs: T): number {
  let s = 0;
  for (const x of xs) s += x;
  return s;
}
function spell<S extends string>(s: S): string {
  let out = "";
  for (const c of s) out += c + ".";
  return out;
}
function main(): number {
  check(top === "ab", 1);
  let out = "";
  for (const x of [1, 2, 3]) out += x;
  check(out === "123", 2);
  const t: [number, string] = [4, "five"];
  out = "";
  for (const y of t) out += y;
  check(out === "4five", 3);
  const ro: readonly number[] = [5, 6];
  out = "";
  for (const v of ro) out += v;
  check(out === "56", 4);
  const pick = (c: boolean): number[] | string[] => (c ? [7] : ["x", "y"]);
  out = "";
  for (const v of pick(false)) out += v;
  check(out === "xy", 5);
  const m = "a1b2".match(/\d/g);
  out = "";
  if (m !== null) for (const d of m) out += d;
  check(out === "12", 6);
  let count = 0;
  out = "";
  for (const c of "a😀b") {
    count++;
    out += c.length;
  }
  check(count === 3 && out === "121", 7);
  const lit: "ab" | "cd" = "cd";
  out = "";
  for (const c of lit) out += c;
  check(out === "cd", 8);
  const mixed: (string | number[])[] = ["pq", [8, 9]];
  out = "";
  for (const part of mixed) for (const e of part) out += e;
  check(out === "pq89", 9);
  const map = new Map<string, number>([["a", 1], ["b", 2]]);
  out = "";
  for (const entry of map) out += entry[0] + entry[1];
  check(out === "a1b2", 10);
  const set = new Set<number>([3, 4, 3]);
  out = "";
  for (const v of set) out += v;
  check(out === "34", 11);
  const sets: Set<string> | Set<number> = new Set<number>([1]);
  out = "";
  for (const v of sets) out += v;
  check(out === "1", 12);
  const bytes = new Uint8Array([9, 10]);
  out = "";
  for (const b of bytes) out += b;
  check(out === "910", 13);
  const grows = [1, 2];
  out = "";
  for (const g of grows) {
    if (grows.length < 4) grows.push(g * 10);
    out += g + ",";
  }
  check(out === "1,2,10,20,", 14);
  out = "";
  for (let x of [1, 2]) {
    x = x * 2;
    out += x;
  }
  check(out === "24", 15);
  const fns: (() => number)[] = [];
  for (const x of [5, 6]) fns.push(() => x);
  check(fns.map((f) => f()).join() === "5,6", 16);
  let outside = 0;
  out = "";
  for (outside of [11, 12]) out += outside;
  check(out === "1112" && outside === 12, 17);
  for (last of ["p", "q"]) {}
  check(last === "q", 18);
  log = "";
  for (const x of source()) log += x;
  check(log === "s123", 19);
  check(sum([1, 2, 3]) === 6 && spell("ab") === "a.b.", 20);
  out = "";
  for (const x of [1, 2, 3, 4]) {
    if (x === 2) continue;
    if (x === 4) break;
    out += x;
  }
  check(out === "13", 21);
  out = "";
  for (const x of [1, 2]) {
    const x = "s";
    out += x;
  }
  check(out === "ss", 22);
  let mixedOut: string | number = 0;
  out = "";
  for (mixedOut of ["u", "v"]) out += mixedOut.toUpperCase();
  check(out === "UV" && typeof mixedOut === "string", 23);
  return failed;
}

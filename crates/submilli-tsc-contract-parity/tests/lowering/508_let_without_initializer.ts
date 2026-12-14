// result: 0
// A `let` without an initializer (INT-022, D-360): `undefined` until it is
// assigned, as in JavaScript, a slot of its type with `undefined`: read
// where TypeScript's flow walk proves it assigned (in both branches, in a
// closure called after the write), of a type that holds `undefined` read
// before, declared again each pass of a loop, captured each pass, of a
// type parameter's type, a global of a type that holds `undefined`, and
// TypeScript's evolving `let x;`. (A module-level one whose type excludes
// `undefined` is row `required-initializer`'s error and `let x!: T` row
// `definite-assignment-assertion`'s, PRF-002.)
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
let topLate: string | undefined;
topLate = "t";
function lastOf<T>(xs: T[]): T | undefined {
  let found: T | undefined;
  let seen: T;
  for (const x of xs) {
    seen = x;
    found = seen;
  }
  return found;
}
function main(): number {
  let a: number;
  a = 1;
  check(a === 1, 1);
  let b: string | undefined;
  check(b === undefined, 2);
  b = "b";
  check(b === "b", 3);
  let c: number;
  if (a > 0) {
    c = 2;
  } else {
    c = 3;
  }
  check(c === 2, 4);
  let out = "";
  const fns: (() => string)[] = [];
  for (let i = 0; i < 3; i++) {
    let v: number | undefined;
    out += String(v);
    v = i;
    let w: string;
    w = "w" + String(i);
    fns.push(() => w + String(v));
  }
  check(out === "undefinedundefinedundefined", 5);
  check(fns.map((f) => f()).join() === "w00,w11,w22", 6);
  check(lastOf([1, 2]) === 2 && lastOf<string>([]) === undefined, 7);
  check(topLate === "t", 10);
  let evolving;
  evolving = 5;
  evolving = evolving + 1;
  check(evolving === 6, 11);
  evolving = "s";
  check(evolving.length === 1, 12);
  let d: number;
  const read = (): number => d;
  d = 8;
  check(read() === 8, 14);
  return failed;
}

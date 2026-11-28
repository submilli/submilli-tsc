// result: 0
// A read, in a default of a destructuring pattern, of an earlier name of
// the same pattern, which TypeScript types `any` while the name's type is
// circular (row `circular-pattern-read`): where the place its value
// reaches takes the name's resolved type by TypeScript's criterion there,
// it is the read of the name's slot (INT-088, I-454, D-523).
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function id<T>(x: T): T {
  return x;
}
function tag(strings: readonly string[], x: string): string {
  return strings[0] + x + strings[1];
}
function main(): number {
  const [a, b = id(a as string)] = id(["x"]);
  check(b === "x", 1);
  const [c, d = id(c + "!")] = id(["x"]);
  check(d === "x!", 2);
  const [e, f = id(e.length)] = id(["xyz"]);
  check(f === 3, 3);
  const [g, h = id(g satisfies string)] = id(["x"]);
  check(h === "x", 4);
  const [i, j = i] = id(["x"]);
  check(j === "x", 5);
  const [k, l = id(k * 2)] = id([3]);
  check(l === 6, 6);
  const [m, n = id(`<${m}>`)] = id(["x"]);
  check(n === "<x>", 7);
  const [o, p = id(o === "x")] = id(["x"]);
  check(p === true, 8);
  const [q, r = id(typeof q)] = id(["x"]);
  check(r === "string", 9);
  const [s, t = id(-s)] = id([3]);
  check(t === -3, 10);
  const [u, v = id(u < 2)] = id([3]);
  check(v === false, 11);
  const { a: w, b: x = id(w as string) } = id({ a: "y", b: undefined as string | undefined });
  check(x === "y", 12);
  const [y, z = id((y satisfies string).length)] = id(["ab"]);
  check(z === 2, 13);
  const [aa, ab = tag`<${aa}>`] = id(["x"]);
  check(ab === "<x>", 14);
  const rec: Record<string, number> = { k: 4 };
  const [ac, ad = id<number>(ac.k)] = id([rec]);
  check(ad === 4, 15);
  return failed;
}

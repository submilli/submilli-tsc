// result: 0
// A recursive alias whose utility type is met again in the arguments of
// another's label, and a JSON-like alias of a union beside `null`, each
// holding values TypeScript lets into them.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
type A = { k: number; m: Pick<Partial<A>, "k"> };
type Json = number | string | Json[];
function id<U>(x: U): U {
  return x;
}
function main(): number {
  check(String(id<A | null>(null)) === "null", 1);
  const words: Json | null = id<Json | null>("a,b".split(","));
  check(JSON.stringify(words) === "[\"a\",\"b\"]", 2);
  const n: Json | null = id<Json | null>(3);
  check(String(n) === "3", 3);
  return failed;
}

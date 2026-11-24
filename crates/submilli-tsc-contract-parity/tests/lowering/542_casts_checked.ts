// result: 0
// Casts TypeScript's assignability does not prove (INT-023, D-399): the
// contract's `Cast` whose check is the cast's type, which the back end
// tests the value against (rows `checked-as`, O-40), here with values
// that pass the test: primitives, literals, unions, objects, arrays,
// tuples, enums, template literals, interfaces of fields (of the
// script) and of the global scope (`Map`, `Set`, `RegExp`), aliases (a
// recursive one too) and intersections, from `unknown` and from a union.
// (A function type and an interface's method are refused: row
// `cast-targets`.)
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
type Box = { v: number; label?: string };
type Tree = { v: number; kids: Tree[] };
type A = { a: number };
type B = { b: string };
interface Sized { readonly length: number }
enum Color { Red, Green }
enum Suit { Hearts = "h", Spades = "s" }
function pick(v: string | number): number {
  return (v as number) + 1;
}
function main(): number {
  const u: unknown = 3;
  check((u as number) * 2 === 6, 1);
  const s: unknown = "abc";
  check((s as string).length === 3, 2);
  check((s as "abc") === "abc", 3);
  check(pick(4) === 5, 4);
  const mixed: unknown = "x";
  const either = mixed as string | number;
  check(typeof either === "string", 5);
  const box: unknown = { v: 2 };
  check((box as Box).v === 2, 6);
  const arr: unknown = [1, 2, 3];
  check((arr as number[]).length === 3, 7);
  const pair: unknown = [1, "b"];
  const tuple = pair as [number, string];
  check(tuple[0] === 1 && tuple[1] === "b", 8);
  const one: unknown = 1;
  check((one as Color) === Color.Green, 9);
  const spade: unknown = "s";
  check((spade as Suit) === Suit.Spades, 10);
  const id: unknown = "id-7";
  check((id as `id-${number}`).length === 4, 11);
  const sized: unknown = { length: 5 };
  check((sized as Sized).length === 5, 14);
  const map: unknown = new Map<string, number>([["a", 1]]);
  check((map as Map<string, number>).get("a") === 1, 15);
  const tree: unknown = { v: 1, kids: [{ v: 2, kids: [] }] };
  const t = tree as Tree;
  check(t.v + t.kids[0].v === 3, 16);
  const ab: unknown = { a: 1, b: "xy" };
  const both = ab as A & B;
  check(both.a + both.b.length === 3, 17);
  const set: unknown = new Set<number>([4]);
  check((set as Set<number>).has(4), 18);
  const re: unknown = /a+/;
  check((re as RegExp).test("caa"), 19);
  return failed;
}

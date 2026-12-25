// result: 3 3 x x-y 4 1|2 q 3 z|x,y0|true|false|false|true|false|a+b|c
// `new Array` of elements and of none, and `instanceof Array` (INT-160,
// SUB-2694, I-560): the constructor's rest signature, spread too, through a
// `const` of the constructor and a union of two; `new Array(n)` stays
// STC0040's (O-180). `instanceof Array` is `Array.isArray`.
function elements(): string {
  const a = new Array(1, 2, 3);
  const b = new Array<string>("x");
  const c = new Array("x", "y");
  const d: number[] = new Array();
  d.push(4);
  const e = new Array<number>();
  e.push(1);
  return `${a.length} ${a[2]} ${b[0]} ${c.join("-")} ${d[0]} ${e.length}`;
}
function spread(): string {
  const xs: string[] = ["p", "q"];
  const a = new Array(...xs);
  const b = new Array("z", ...xs);
  return `${a.length} ${a[1]} ${b.length} ${b[0]}`;
}
function held(): string {
  const C = Array;
  const D: typeof Array | typeof Uint8Array = Array;
  return new C("x", "y").join() + String(new D().length);
}
function is(x: unknown): boolean { return x instanceof Array; }
function part(x: string[] | string): string { return x instanceof Array ? x.join("+") : x; }
function main(): string {
  return [elements(), spread(), held(), is([1]), is("s"), is({ length: 1 }), is("abc".match(/b/)), is(null), part(["a", "b"]), part("c")].join("|");
}

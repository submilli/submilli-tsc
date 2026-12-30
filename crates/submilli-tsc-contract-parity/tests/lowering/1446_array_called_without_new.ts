// result: 1,2 x 0 0 p,q,r|0,0,0 k-k ,, 2:0|a,b|1,2 3,4|m,n|RangeError RangeError|[[],[]]true
// `Array(…)` without `new` (INT-446, SUB-2823, I-908): what `new Array(…)`
// makes, of elements, of none and of a spread beside one; `Array(n).fill(v)`
// (D-1003) of `n` copies, with JavaScript's `RangeError`; the constructor by
// another name, at its type arguments and as a parameter.
function elements(): string {
  const a = Array(1, 2);
  const b = Array("x");
  const c = Array<string>();
  const d: string[] = Array();
  const e = Array("p", ...["q", "r"]);
  return `${a.join()} ${b.join()} ${c.length} ${d.length} ${e.join()}`;
}
function filled(n: number): string {
  let calls = 0;
  const count = (): number => { calls += 1; return n; };
  const zeros = Array<number>(count()).fill(0);
  return `${zeros.join()} ${Array(2).fill("k").join("-")} ${Array(3).fill(null).join()} ${Array(2).fill(0).length}:${calls - 1}`;
}
function named(): string {
  const make = Array;
  return make("a", "b").join();
}
function passed(make: typeof Array): string {
  return `${make(1, 2).join()} ${new make(3, 4).join()}`;
}
function instantiated(): string {
  return (Array<string>)("m", "n").join();
}
function thrown(n: number): string {
  try {
    return Array(n).fill(0).join();
  } catch (e) {
    return e instanceof RangeError ? "RangeError" : "other";
  }
}
function shared(): string {
  const rows = Array<number[]>(2).fill([]);
  return JSON.stringify(rows) + String(rows[0] === rows[1]);
}
function main(): string {
  return [elements(), filled(3), named(), passed(Array), instantiated(), `${thrown(-1)} ${thrown(1.5)}`, shared()].join("|");
}

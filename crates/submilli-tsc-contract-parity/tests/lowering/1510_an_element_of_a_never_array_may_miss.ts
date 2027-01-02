// result: 0
// An element of an array that TypeScript types `never[]` (I-3784, INT-546): where the array has
// none there, each check and each place of `undefined` takes the missing value, and where another
// name filled the array, the element is what it holds, with Node's result.
let failed = 0;
function check(id: number, actual: string, expected: string): void {
  if (actual !== expected) {
    console.log(`${id}: ${actual}`);
    if (failed === 0) {
      failed = id;
    }
  }
}
const show = (v: unknown): string => (v === undefined ? "undefined" : JSON.stringify(v));
let kept: number | undefined;
let top: number[] = [];
const topEmpty = (top = []);
class Holder {
  xs = [];
}
function issue(): string {
  let b: string[] = [];
  const c = (b = []);
  return c[0] ?? "e";
}
function member(): string {
  const c = { x: [] };
  return c.x[0] ?? "e";
}
function uses(fill: unknown[]): string {
  const c = { x: [] };
  (c.x as unknown[]).push(...fill);
  const out: string[] = [];
  out.push(show(c.x[0] ?? 5), show(c.x[0] || 5), show(c.x[0] ?? c.x[1] ?? 6));
  out.push(show(!c.x[0]), c.x[0] ? "t" : "f", typeof c.x[0]);
  out.push(show(c.x[0] === undefined), show(c.x[0] === null), show(c.x[9] ?? 7));
  if (c.x[0]) {
    out.push("if");
  }
  let n = 0;
  for (let i = 0; c.x[i] !== undefined; i++) {
    n++;
  }
  out.push(String(n));
  return out.join();
}
function places(fill: number[]): string {
  const c = { x: [] };
  (c.x as number[]).push(...fill);
  const given = (p?: number): string => show(p);
  const byDefault = (p = 4): string => show(p);
  const result = (): number | undefined => c.x[0];
  const o: { a?: number } = { a: c.x[0] };
  const list: (number | undefined)[] = [c.x[0], 1];
  kept = c.x[0];
  return [
    given(c.x[0]),
    byDefault(c.x[0]),
    show(result()),
    show(o.a),
    show(list[0]),
    show(kept),
    show(c.x[0] as number | undefined),
    show((c.x[0] as number) ?? 8),
  ].join();
}
function carried(w: boolean, fill: number[]): string {
  const c = { x: [] };
  (c.x as number[]).push(...fill);
  return [show((w ? c.x[0] : 1) ?? 2), show((w && c.x[0]) ?? 3), show(w ? (c.x[0] ?? 4) : c.x[0] === undefined)].join();
}
function others(): string {
  const h = new Holder();
  const m = new Map([["k", []]]);
  const read = (): unknown => topEmpty[0] ?? "t";
  const before = read();
  top.push(3);
  return [show(h.xs[0] ?? "h"), show(m.get("k")![0] ?? "m"), show(before), show(read())].join();
}
// An `undefined` that the array holds is a value, which a local keeps.
function present(): string {
  const c = { x: [] };
  (c.x as (number | undefined)[]).push(undefined);
  const r = c.x[0];
  let t: number | undefined = 1;
  t &&= c.x[0];
  return [show(r), show([r].length), show(t), show(c.x[0] ?? 5)].join();
}
function chained(fill: { v: number }[]): string {
  const c = { x: [] };
  (c.x as { v: number }[]).push(...fill);
  const first = (c.x[0] as { v: number })?.v ?? 5;
  return [show(first), (c.x[0] as { v: number })?.v ? "t" : "f"].join();
}
// Where nothing takes it, a missing element throws, as of any array.
function thrown(run: () => unknown): string {
  try {
    return show(run());
  } catch (e) {
    return e instanceof MissingValueError ? "missing" : "other";
  }
}
function main(): number {
  check(1, issue(), "e");
  check(2, member(), "e");
  check(3, uses([]), "5,5,6,true,f,undefined,true,false,7,0");
  check(4, uses([3]), "3,3,3,false,t,number,false,false,7,if,1");
  check(5, uses([0, 1]), "0,5,0,true,f,number,false,false,7,2");
  check(6, uses([null, "s"]), '5,5,"s",true,f,object,false,true,7,2');
  check(7, places([]), "undefined,4,undefined,undefined,undefined,undefined,undefined,8");
  check(8, places([2]), "2,2,2,2,2,2,2,2");
  check(9, carried(true, []), "2,3,4");
  check(10, carried(false, []), "1,false,true");
  check(11, carried(true, [6]), "6,6,6");
  check(12, others(), '"h","m","t",3');
  check(13, present(), "undefined,1,undefined,5");
  check(16, chained([]), "5,f");
  check(17, chained([{ v: 2 }]), "2,t");
  const c = { x: [] };
  check(14, thrown(() => String(c.x[0])), "missing");
  check(15, thrown(() => [c.x[0]!].length), "missing");
  return failed;
}

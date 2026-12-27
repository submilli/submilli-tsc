// result: [0,0,0,1]4|7,7,8|1,1|2,2|a,a|p,p|t|x-x|true,false|[[5,0],[0,0]]|[[1],[1]]true|0,1,4|[1,1]["a"][null,null]|aaaaa|2:undefined|k,k|2,2:2|v|[]:n,v|[]:n,v|[0,0]:n,v|RangeError:n|RangeError:n|RangeError:n|RangeError:n|RangeError:n
// `new Array(n).fill(v)` (INT-154, D-1003, SUB-2806): `n` copies of `v`,
// one value and no hole, with JavaScript's `RangeError` of an invalid `n`
// thrown before `v` runs.
enum Size { Two = 2, Three = 3 }
let calls: string[] = [];
function traced<T>(name: string, value: T): T {
  calls.push(name);
  return value;
}
function made(n: number): string {
  calls = [];
  try {
    const xs = new Array<number>(traced("n", n)).fill(traced("v", 0));
    return JSON.stringify(xs) + ":" + calls.join();
  } catch (e) {
    return (e instanceof RangeError ? "RangeError" : "other") + ":" + calls.join();
  }
}
function grown(): string {
  const xs = new Array<number>(3).fill(0);
  xs.push(1);
  return JSON.stringify(xs) + xs.length;
}
function cast(): string {
  const xs = (new Array(3) as number[]).fill(7);
  xs[2] += 1;
  return xs.join();
}
function asserted(): string {
  const a = (new Array<string | number>(2)! as string[]).fill("1");
  const b = ((new Array(2) satisfies unknown[])! as unknown as number[]).fill!(2);
  return a.join() + "|" + b.join();
}
function viewed<T>(v: T): T[] { return (new Array<unknown>(2) as T[]).fill(v); }
class Flags {
  readonly cells: boolean[];
  constructor(n: number) { this.cells = new Array<boolean>(n).fill(true); }
}
function flags(): string {
  const f = new Flags(2);
  f.cells[1] = false;
  return f.cells.join();
}
function matrix(): string {
  const m = Array.from({ length: 2 }, () => new Array<number>(2).fill(0));
  m[0][0] = 5;
  return JSON.stringify(m);
}
function shared(): string {
  const m = new Array<number[]>(2).fill([]);
  m[0].push(1);
  return JSON.stringify(m) + String(m[0] === m[1]);
}
function repeat<T>(n: number, v: T): T[] { return new Array<T>(n).fill(v); }
function sized<N extends number>(n: N, s: Size): string {
  return new Array<string>(n).fill("a").join("") + new Array<string>(s).fill("a").join("");
}
function missing(): string {
  const xs = new Array<number | undefined>(2).fill(undefined);
  return xs.length + ":" + String(xs[1]);
}
function order(): string {
  let n = 0;
  const xs = new Array<number>(n = 2).fill(n);
  return xs.join() + ":" + n;
}
function thrown(): string {
  const fail = (): number => { throw new Error("v"); };
  try { return new Array<number>(2).fill(fail()).join(); } catch (e) { return (e as Error).message; }
}
const TOP = new Array(2)["fill"]("k");
function main(): string {
  return [
    grown(), cast(), asserted(), viewed("a").join(), (<string[]>new Array<unknown>(2)!).fill("p").join(), new Array("s").fill("t").join(), new Array(2).fill("x").join("-"), flags(), matrix(), shared(),
    new Array(3).fill(null).map((_, i) => i * i).join(),
    JSON.stringify(repeat(2, 1)) + JSON.stringify(repeat(1, "a")) + JSON.stringify(repeat(2, null)),
    sized(3, Size.Two), missing(), TOP.join(), order(), thrown(),
    ...[0, -0, 2, -1, 1.5, NaN, Infinity, 2 ** 32].map(made),
  ].join("|");
}

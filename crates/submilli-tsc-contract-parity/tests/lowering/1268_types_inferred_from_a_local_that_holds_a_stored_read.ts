// result: 0
// A use whose type TypeScript infers from a local that holds a stored read
// (I-1555), a `??` or a `||` whose right operand is `undefined` beside a read that
// may find none (I-1556), an array declared empty that is tested before it is
// read (I-1558) and a type the strict comparison refuses only of the read's own
// (I-1559): each as JavaScript, with the value missing and present (INT-148).
// checked again: the strict comparison's error is of the first check alone
let failures = 0;
function check(got: unknown, expected: string, what: string): void {
  if (String(got) !== expected) {
    console.log(what, String(got));
    failures++;
  }
}
let G: number | undefined = 1;
let H: number | undefined = 1;
let W: number | undefined = 1;
let S: string | undefined = "";
const full = [0, 1, 2, 3, 4, 5];
function id<T>(x: T): T {
  return x;
}
function show(x: unknown): string {
  return String(x);
}
function second(...all: unknown[]): string {
  return String(all[1]);
}

function call(xs: number[]): number {
  G = xs[5];
  const v = G;
  return id(v) ?? 2;
}
function calledLocal(xs: number[]): number {
  G = xs[5];
  const v = G;
  const t = id(v);
  return t ?? 2;
}
function literals(xs: number[]): string {
  G = xs[5];
  const a = G,
    b = [a];
  return String([a].length) + String(b[0]) + [...[a]].length + second(...[a, a]);
}
function template(xs: number[]): string {
  G = xs[5];
  const v = G;
  const m: Record<string, number> = {};
  m[`${v}`] = 1;
  return (`${v}` as const) + JSON.stringify(m);
}
function assigned(xs: number[]): string {
  G = xs[5];
  let v: number | undefined;
  let w;
  return show((v = G)) + show(v) + show((w = G)) + show(w);
}
function loop(xs: number[], us: (number | undefined)[]): string {
  G = xs[5];
  const v = G;
  for (let q of us) {
    q = v;
    return String(q ?? 4);
  }
  return "none";
}
function autoTyped(xs: number[]): string {
  G = xs[5];
  const v = G;
  let k = null;
  k = v;
  return String(k ?? 4);
}
function pushed(xs: number[]): string {
  G = xs[5];
  const v = G;
  const a = [];
  a.push(v);
  return String(a[0] ?? 4);
}
function passedOn(xs: number[]): string {
  G = xs[5];
  let r = W;
  r = G;
  H = r;
  return String(H ?? 3);
}
let K;
function moduleVariable(u: unknown): string {
  S = JSON.stringify(u);
  const t = S;
  K = t;
  return typeof K;
}
function besideStored(xs: number[], os: { a: number }[], u: unknown): string {
  G = xs[5];
  H = xs[6];
  S = ["t"][xs.length];
  const v = xs[5];
  return [
    id(v ?? H) ?? 2,
    id(xs[7] ?? H) ?? 2,
    String(id(os[7]?.a ?? H)),
    String(id((G as number) ?? H)),
    String(id(JSON.stringify(u) ?? S)),
  ].join(" ");
}

function orUndefined(ns: number[], u: number | undefined): string {
  const z = ns[5] ?? u;
  const r = ns[5] || undefined;
  return [String(z ?? 4), String((ns[5] ?? u) ?? 4), String((ns[5] ?? undefined) === undefined), typeof r].join(" ");
}
function testedElement(xs: number[]): string {
  G = xs[5];
  const a = [];
  a.push(G);
  if (a[0] !== undefined) {
    return a[0].toFixed(1);
  }
  return "none";
}

function wider(xs: number[]): string {
  G = xs[5];
  const a = [G];
  const b: (number | undefined)[] = a;
  const o = { x: G };
  const p: { x?: number } = o;
  const m = new Map([["k", G]]);
  const n: Map<string, number | undefined> = m;
  return String(b[0]) + String(p.x) + String(n.get("k"));
}

function main(): number {
  check([call([]), call(full), calledLocal([]), calledLocal(full)], "2,5,2,5", "a call");
  check([literals([]), literals(full)], "1undefined1undefined,1515", "literals");
  check([template([]), template(full)], 'undefined{"undefined":1},5{"5":1}', "a template");
  check([assigned([]), assigned(full)], "undefinedundefinedundefinedundefined,5555", "an assignment's value");
  check([loop([], [1]), loop(full, [1])], "4,5", "a loop's variable");
  check([autoTyped([]), autoTyped(full), pushed([]), pushed(full)], "4,5,4,5", "what is typed by what is stored");
  check([passedOn([]), passedOn(full)], "3,5", "a store the rule does not know");
  check([moduleVariable(undefined), moduleVariable(1)], "undefined,string", "a variable of no type");
  check(besideStored([], [], undefined), "2 2 undefined undefined t", "beside a stored read");
  check(besideStored(full, [], 1), "5 2 undefined 5 1", "beside a stored read, present");
  check([orUndefined([], undefined), orUndefined([], 3), orUndefined(full, 3)], "4 4 true undefined,3 3 true undefined,5 5 false number", "`?? undefined`");
  check([testedElement([]), testedElement(full)], "none,5.0", "a tested element");
  check([wider([]), wider(full)], "undefinedundefinedundefined,555", "a wider type");
  return failures;
}

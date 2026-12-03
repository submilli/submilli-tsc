// result: 0
// Evolving arrays (INT-119, D-665): an array declared empty, whose type
// TypeScript's flow analysis evolves through its pushes, element writes
// and assignments, is held in a slot of `unknown[]` and read at the type
// the flow walk gives each read; its mutations (`push`, `unshift`,
// `xs[i] = v`, `length`) act on the slot itself.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
const globals = [];
globals.push("g");
globals.push(2);
const globalFirst: string | number = globals[0];
const globalLength: number = globals.length;
function generic<T>(v: T): T[] {
  const xs = [];
  xs.push(v);
  return xs;
}
function grown(flag: boolean): number[] {
  const xs = [];
  if (flag) {
    xs.push(1);
  } else {
    xs.push(2, 3);
  }
  return xs;
}
function main(): number {
  const a = [];
  a.push(1, 2);
  a.unshift(0);
  check(a.join(",") === "0,1,2", 1);
  const b = [];
  b.push(...[3, 4], ...a);
  check(b.length === 5 && b[4] === 2, 2);
  const c = [];
  c[0] = "x";
  c[1] = "y";
  check(c.join("") === "xy", 3);
  const d = [];
  d.push(1);
  d.length = 0;
  check(d.length === 0, 4);
  check(generic("s")[0] === "s" && generic(2)[0] === 2, 5);
  const e = [];
  e.push({ k: 1 });
  e.push({ k: 2, j: "s" });
  check(e.map((o) => o.k).join(",") === "1,2" && e[1].j === "s" && e[0].j === undefined, 6);
  const f = [];
  for (const x of [1, 2, 3]) {
    if (x > 1) {
      f.push(x * 2);
    }
  }
  let sum = 0;
  for (const x of f) {
    sum += x;
  }
  check(sum === 10, 7);
  const g = [];
  g.push(1);
  const [first, ...rest] = g;
  check(first === 1 && rest.length === 0, 8);
  const h = [];
  h.push(true);
  const copy = [...h, false];
  check(copy.length === 2 && copy[0], 9);
  const i = [];
  i.push(1);
  i.push("two");
  check(i.map((v) => typeof v).join(",") === "number,string", 10);
  const j = [];
  check(j.push(5) === 1 && j.unshift(4) === 2, 11);
  const k = [];
  k.push(() => 7);
  check(k[0]() === 7, 12);
  const l = [];
  l.push(null);
  l.push(1);
  check(l[0] === null && l[1] === 1, 13);
  let m = [];
  m.push(1);
  m = [2, 3];
  m.push(4);
  check(m.join(",") === "2,3,4", 14);
  const n = [];
  n.push(1n);
  check(n[0] === 1n, 15);
  const o = [];
  o.push([1]);
  o[0].push(2);
  check(o[0].length === 2, 16);
  const p = [];
  const q = (p.push(1), p);
  check(q.length === 1, 17);
  let u;
  u = [];
  u.push("u");
  check(u[0] === "u", 18);
  const r = [];
  r?.push(1);
  r.push?.(2);
  (r).push(3);
  check(r.join(",") === "1,2,3" && r?.length === 3, 19);
  check(globalFirst === "g" && globalLength === 2, 20);
  check(grown(true).join(",") === "1" && grown(false).join(",") === "2,3", 21);
  const s = [];
  const push = () => s.push(9);
  push();
  check(s.length === 1, 22);
  const t = [];
  t.push(1);
  const aliased = t;
  aliased.push(2);
  check(t.length === 2, 23);
  const w = [];
  w.push(1);
  if (w.length > 0 && w[0] === 1) {
    w.push(2);
  }
  check(w.length === 2, 24);
  return failed;
}

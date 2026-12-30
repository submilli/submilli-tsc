// result: 0
// A pattern's circular read in every expression a default's call or cast
// holds, as TypeScript's check at the name's type decides it (INT-104): a
// logical assignment's target, the sources and the targets of a
// destructuring assignment, computed keys of literals, patterns and
// bindings, an assignment's right side, a spread later in a literal, a
// spread among many into a rest of a union of tuples, and literals a
// constructor takes.
function id<T>(x: T): T {
  return x;
}
class Box {
  v: number;
  constructor(o: { k: number }) {
    this.v = o.k;
  }
}
function total(...xs: [number] | number[]): number {
  return xs.reduce((sum, x) => sum + x, 0);
}
let failed = 0;
function check(got: unknown, expected: unknown, line: number): void {
  if (got !== expected) {
    console.log(line, String(got));
    failed = failed === 0 ? line : failed;
  }
}
const w: { a: 1 | 2; [k: string]: number } = { a: 1 };
const [k1, l1 = id((w[k1] ??= 2))] = id(["a" as const]);
const [k2, l2 = id((w[k2] ||= 3))] = id(["b"]);
const [k3, l3 = id((w[k3] &&= 2))] = id(["a" as const]);
const cells = [1, 2, 3];
const [i1, d1 = id([cells[i1]] = [4])] = id([0]);
const slots: { [k: string]: number } = { a: 1 };
const [i2, d2 = id(({ q: slots[i2] } = { q: 6 }))] = id(["z"]);
let q1 = 0;
const [i3, d3 = id(({ [i3]: q1 } = slots))] = id(["a"]);
let q2 = 0;
const [i4, d4 = id(({ q: q2 = i4 } = { q: undefined as number | undefined }))] = id([9]);
let q3 = "";
const [i5, d5 = id<string[]>(([q3] = i5))] = id([["x", "y"]]);
let n = 10;
const [r1, e1 = id((n -= r1))] = id([3]);
const [r2, e2 = id((n = r2))] = id([5]);
let word = "a";
const [r3, e3 = id((word += r3))] = id([7]);
const [b1, { [b1]: m1 } = slots] = id(["a"]);
const [b2, { [b2]: m2, ...rest2 } = { a: 1, b: 2 } as { [k: string]: number }] = id(["a" as const]);
const [b3, { [b3]: m3 = b3.length } = { zz: undefined } as { [k: string]: number | undefined }] = id(["zz"]);
const [s1, o1 = id<{ [k: string]: number }>({ b: 1, ...{ [s1]: 2 } })] = id(["c" as const]);
const [s2, o2 = id({ [s2]: () => 4 })] = id(["f"]);
const [s3, o3 = id({ b: 1, [s3]: () => 1 })] = id(["c" as const]);
const [x1, y1 = new Map<number, number>([[x1, x1 + 1]])] = id([1]);
const [x2, y2 = new Set<number>([x2, 2, x2])] = id([1]);
const [x3, y3 = new Box({ k: x3 }).v] = id([8]);
const [x4, y4 = Object.keys({ k: x4 }).length] = id([8]);
const [t1, z1 = id(total(...t1, ...t1, 1, ...t1))] = id([[1, 2] as [number, number]]);
const [c1, v1 = id((c1 || "d") as string)] = id([""]);
const [c2, v2 = id<string>(c2[1] ?? "none")] = id([["x", "y"]]);
const { p: c3, c: v3 = id<number>(c3?.length ?? 0) } = id({ p: "xyz" as string | undefined, c: undefined as number | undefined });
const [g1, h1 = id<{ b?: string }>({ [g1]: 5 }).b ?? "none"] = id(["zz" as const]);
const [g2, h2 = id(named({ b: "q", [g2]: 5 }))] = id(["zz" as const]);
function named(o: { b?: string }): string {
  return o.b ?? "none";
}
function local(): number {
  let count = 0;
  const [a, b = id((count += a, count)), c = id<number>(b * a)] = id([4]);
  return b * 100 + c;
}
function parameters([a, { [a]: b } = slots] = id(["a"])): string {
  return `${a}${b}`;
}
function main(): number {
  check(`${k1}${l1}${k2}${l2}${k3}${l3}`, "a1b3a2", 1);
  check(JSON.stringify([w, cells, i1, d1]), '[{"a":2,"b":3},[4,2,3],0,[4]]', 2);
  check(JSON.stringify([i2, d2, slots]), '["z",{"q":6},{"a":1,"z":6}]', 3);
  check(`${i3}${q1}${JSON.stringify(d3)}`, 'a1{"a":1,"z":6}', 4);
  check(`${i4}${q2}${typeof d4}`, "99object", 5);
  check(`${q3}${d5.length}${i5.length}`, "x22", 6);
  check([r1, e1, r2, e2, n].join(), "3,7,5,5,5", 7);
  check(`${r3}${e3}${word}`, "7a7a7", 8);
  check(`${b1}${m1}${b2}${m2}${JSON.stringify(rest2)}${b3}${m3}`, 'a1a1{"b":2}zz2', 9);
  check(JSON.stringify([s1, o1, s2, s3, o3.b]), '["c",{"b":1,"c":2},"f","c",1]', 10);
  check(Object.keys(o2).join(), "f", 11);
  check(`${y1.get(1)}${x1}${y2.size}${x2}${y3}${x3}${y4}${x4}`, "21218818", 12);
  check(z1 + t1.length, 12, 13);
  check(`${c1}${v1}${c2.length}${v2}${c3}${v3}`, "d2yxyz3", 14);
  check(local(), 416, 15);
  check(parameters(), "a1", 16);
  check(parameters(["z"]), "z6", 17);
  check(`${g1}${h1}${g2}${h2}`, "zznonezzq", 18);
  return failed;
}

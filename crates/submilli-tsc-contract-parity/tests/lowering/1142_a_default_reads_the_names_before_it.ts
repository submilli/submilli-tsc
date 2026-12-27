// result: 0
// A default of a destructuring pattern reads the names before it at their own
// types, wherever its value goes: the check that gives a default its type is the
// one its tree is of (D-1056; upstream's `destructuring/defaults_shape_object_literal`).
type Point = { x: number; y?: number };
let failed = 0;
function check(got: unknown, expected: unknown, id: number): void {
  if (got !== expected) {
    console.log(id, String(got));
    failed = failed === 0 ? id : failed;
  }
}
function given({ x, y = x + 1 }: Point, [m, n = m * x]: [number, number?] = [x]): string {
  return [x, y, m, n].join();
}
const { p, q = p } = { p: [1, 2], q: [3] };
const { r, s = r } = { r: "a" };
function looped(): string {
  let out = "";
  for (const { k, v = k * 2 } of [{ k: 1 }, { k: 2, v: 9 }]) {
    out += `${k}${v};`;
  }
  for (const [word, size = word.length] of [["ab"]]) {
    out += `${word}${size}`;
  }
  return out;
}
function main(): number {
  const { a, b = a } = { a: 1 };
  check(a + b, 2, 1);
  const { name, label = name + "!" } = { name: "hi", label: 2 };
  const written: string | number = label;
  check(written, 2, 2);
  const { c, d = c + 1, e = [c, d], f = { c }, g = () => c, h = c ? "t" : "f" } = { c: 1 };
  check(d, 2, 3);
  check(JSON.stringify([e, f]), '[[1,2],{"c":1}]', 4);
  check(g() + h, "1t", 5);
  const { i, j = i.length, l = `${i}!`, o = (i), t = -i.length } = { i: "xyz" };
  check([j, l, o, t].join(), "3,xyz!,xyz,-3", 6);
  check(given({ x: 1 }), "1,2,1,1", 7);
  check(given({ x: 2, y: 5 }, [7]), "2,5,7,14", 8);
  check(JSON.stringify([p, q]) + r + s, "[[1,2],[3]]aa", 9);
  check(looped(), "12;29;ab2", 10);
  const { u, w = u === 1, z = !u } = { u: 1 };
  check(w && !z, true, 11);
  return failed;
}

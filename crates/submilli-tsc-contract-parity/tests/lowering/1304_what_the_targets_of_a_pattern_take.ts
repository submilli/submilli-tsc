// result: [{"v":null},{"v":null},{"v":null},{"v":null},{"v":"r"}] a b d a1
// Targets of a pattern and a loop's variable, each of a value that is its
// own, beside one that another place holds (I-2004, PRF-117); and the values
// that two calls make by one literal, in one array (I-2008).
type N = { v: string };
type V = { v: string | null };
const mk = () => ({ v: "m" });

function main(): string {
  let s: N = { v: "" };
  let y: N = s;
  let x: V = { v: "x" };
  let z: V = { v: "z" };
  let u: V = { v: "u" };
  let text = "";
  [y, x] = [(s = { v: "a" }), { v: "b" }];
  x.v = null;
  text += s.v;
  ({ a: z = { v: "e" }, b: y } = { a: { v: "c" }, b: (s = { v: "b" }) });
  z.v = null;
  text += " " + y.v;
  for ([y, u] of [[(s = { v: "d" }), { v: "f" }]]) {
    u.v = null;
  }
  text += " " + s.v;
  const p: V = { v: "p" };
  const both = [mk(), mk(), p];
  both[0]!.v = null;
  const copy: V = { v: (s = { v: "r" }).v };
  [y] = [(s = { v: "a" })];
  return JSON.stringify([x, z, u, both[0], copy]) + " " + text + " " + y.v + String(both.length - 2);
}

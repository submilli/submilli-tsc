// result: [{"v":null},{"v":null},{"v":null},{"v":null},{"v":null}] k
// A part of a literal whose member is of one of several values, each made
// there: a spread of a conditional's, and what a computed name may write
// (I-1525, PRF-117).
type V = { v: string | null };

function main(): string {
  const k: string = "k" + String([1].length);
  const b = k.length === 2;
  const kept = { v: "k" };
  const x: { o: V } = [{ ...(b ? { o: { v: "a" } } : { o: { v: "b" } }) }, { o: { v: "c" } }][0]!;
  const y: V = { o: [{ v: "a" }][0]!, [k]: b ? { v: "a" } : { v: "b" } }.o;
  const z: V = { o: { v: "a" }, ["o" + k.slice(2)]: { v: "b" } }.o;
  const w: { o: V } = { o: { v: "a" }, ...(b && { o: { v: "b" } }) };
  const u: V = { [k]: kept, o: { v: "a" } }.o;
  x.o.v = null;
  y.v = null;
  z.v = null;
  w.o.v = null;
  u.v = null;
  return JSON.stringify([x.o, y, z, w.o, u]) + " " + kept.v;
}

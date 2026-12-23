// result: 0
// A read this profile does not narrow, where its use takes the type before
// the narrowing, and a value that is not the tested one any more (rows
// `stable-predicate-reference`, `getter-narrowing` and
// `self-referencing-iife`, O-37 to O-39; PRF-028, D-989).
let failed = 0;
function check(got: string, want: string, id: number): void {
  if (got !== want) {
    console.log(String(id).concat(": ", got));
    if (failed === 0) {
      failed = id;
    }
  }
}
type Value = number | string | null;
class Turn {
  n: number = 0;
  get g(): Value {
    this.n = this.n + 1;
    return this.n === 1 ? 5 : this.n === 2 ? null : "s";
  }
}
type Box = { v: Value };
function show(v: Value): string { return v === null ? "null" : typeof v; }
function given(t: Turn): Value { if (typeof t.g === "number") { return t.g; } return 7; }
function shown(t: Turn): string {
  if (typeof t.g === "number") { return show(t.g).concat(show(t.g), `${t.g}`); }
  return "none";
}
function tested(t: Turn): string { return typeof t.g === "number" && !t.g ? "falsy" : "truthy"; }
function kept(t: Turn): string {
  if (typeof t.g === "number") {
    const box: Box = { v: t.g };
    const all: Value[] = [t.g, t.g];
    return show(box.v).concat(show(all[0]!), show(all[1]!));
  }
  return "none";
}
function once(t: Turn): string {
  const value = t.g;
  if (typeof value === "number") { return String(value + 1); }
  return "none";
}
// A predicate that writes the property it tests.
function isNumber(b: Box, x: Value): x is number { const was = typeof x === "number"; b.v = "w"; return was; }
function predicate(b: Box): string { if (isNumber(b, b.v)) { return show(b.v); } return "none"; }
function kind(b: Box): Value { if (isNumber(b, b.v)) { return b.v; } return null; }
// Elements of one array by several indexes.
function winner(squares: Value[]): Value {
  const lines = [[0, 1, 2], [3, 4, 5]];
  for (const line of lines) {
    const a = line[0]!;
    const b = line[1]!;
    const c = line[2]!;
    if (squares[a] && squares[a] === squares[b] && squares[a] === squares[c]) {
      return squares[a]!;
    }
  }
  return null;
}
function element(xs: Value[], ys: Value[]): string {
  if (xs[0] !== null) {
    ys[0] = null;
    return show(xs[0]);
  }
  return "none";
}
function summed(): number {
  let total = 0;
  (function add(k: number): void {
    total = total + k;
    if (k > 0) { add(k - 1); }
  })(3);
  return total;
}
class Base {
  tag(): string { if ("z" in this) { this.z = "w"; return String(this.z); } return "no"; }
}
class Sub extends Base { z: string = "a"; }
function main(): number {
  check(show(given(new Turn())), "null", 1);
  check(shown(new Turn()), "nullstrings", 2);
  check(tested(new Turn()), "falsy", 3);
  check(kept(new Turn()), "nullstringstring", 4);
  check(once(new Turn()), "6", 5);
  check(predicate({ v: 1 }), "string", 6);
  check(show(kind({ v: 1 })), "string", 7);
  check(show(winner(["x", "o", null, 2, 2, 2])), "number", 8);
  check(show(winner(["x", "o", null, 2, 3, 2])), "null", 9);
  const xs: Value[] = [1];
  check(element(xs, xs), "null", 10);
  check(String(summed()), "6", 11);
  const sub = new Sub();
  check(new Base().tag().concat(sub.tag(), sub.z), "noww", 12);
  return failed;
}

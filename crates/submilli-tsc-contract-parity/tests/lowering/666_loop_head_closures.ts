// result: a|3|tdz|tdz|tdz3|tdz
// A closure of a `for…of`'s value or a `for…in`'s object that names the
// loop's variable (INT-072, D-453, I-283): the name exists there and is
// never initialized, so the closure, created and never called, changes
// nothing, and a call of it throws `ReferenceError`, before the loop or
// after it.
const o = { a: 1 };
function forIn(): string {
  let s = "";
  for (const k in (() => { const f = (): string => k; return o; })()) s += k;
  return s;
}
function forOf(): number {
  let s = 0;
  for (const x of (() => { const f = (): number => x; return [1, 2]; })()) s += x;
  return s;
}
function calledAfter(): string {
  let f: () => number = () => 0;
  for (const x of (() => { f = (): number => x; return [1]; })()) {}
  try { return String(f()); } catch (e) { return e instanceof ReferenceError ? "tdz" : "other"; }
}
function calledDuring(): string {
  try {
    let s = 0;
    for (const x of (() => { const f = (): number => x; f(); return [1]; })()) s += x;
    return String(s);
  } catch (e) {
    return e instanceof ReferenceError ? "tdz" : "other";
  }
}
function innerLoop(): string {
  let h: () => number = () => 0;
  let n = 0;
  for (const x of (() => { for (const q of [1, 2]) n += q; h = (): number => x; return [2]; })()) {}
  try { return String(h()); } catch (e) { return (e instanceof ReferenceError ? "tdz" : "other") + n; }
}
function assignedValue(): string {
  let g: () => number = () => 0;
  for (let a of (() => { g = (): number => (a = 3); return [1]; })()) {}
  try { return String(g()); } catch (e) { return e instanceof ReferenceError ? "tdz" : "other"; }
}
function main(): string {
  return [forIn(), forOf(), calledAfter(), calledDuring(), innerLoop(), assignedValue()].join("|");
}

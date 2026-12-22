// result: 0
// A variable of no written type that something assigns after its
// declaration is `unknown` where TypeScript's flow walk cannot type it (in
// another function, or past a call that may assign it), narrowed by the
// tests of the reading function (row `evolving-variable-fallback`, O-186;
// PRF-027).
let failed = 0;
function check(got: string, want: string, id: number): void {
  if (got !== want) {
    console.log(String(id).concat(": ", got));
    if (failed === 0) {
      failed = id;
    }
  }
}
class T {
  m(): number { return 3; }
}
let b = null;
let x;
let n = undefined;
let quiet = null;
b = "s";
x = new T();
n = 4;
function read() { return b; }
function byTypeof(): string {
  if (typeof b === "object" && b !== null) {
    return "object";
  }
  if (typeof b === "string") {
    return b;
  }
  return "other";
}
function truthy() {
  if (b) {
    return b;
  }
  return "z";
}
function byClass(): number {
  if (x instanceof T) {
    return x.m();
  }
  return 0;
}
function byArray(): number {
  if (Array.isArray(b)) {
    return b.length;
  }
  return -1;
}
function asserted(): string { return String(n!); }
function set(): void { quiet = 7; }
function past(): string {
  quiet = "a";
  set();
  const value = quiet;
  return typeof value === "number" ? "n".concat(String(value)) : "lost";
}
function closed(): string {
  let local = null;
  const get = () => String(local);
  const fill = () => { local ||= "filled"; return String(local); };
  const before = get();
  local = "own";
  return before.concat(get(), fill());
}
function looped(): string {
  let r = "";
  for (const i of [1, 2]) {
    const value = n;
    if (typeof value === "number") {
      r += String(value + i);
    }
  }
  return r;
}
function own(c: boolean): string {
  let y;
  if (c) {
    y = "in";
  }
  return y ?? "none";
}
function main(): number {
  check(String(read()), "s", 1);
  check(byTypeof(), "s", 2);
  check(String(truthy()), "s", 3);
  check(String(byClass()), "3", 4);
  check(String(byArray()), "-1", 5);
  check(asserted(), "4", 6);
  check(past(), "n7", 7);
  check(closed(), "nullownown", 8);
  check(looped(), "56", 9);
  check(own(true).concat(own(false)), "innone", 10);
  return failed;
}

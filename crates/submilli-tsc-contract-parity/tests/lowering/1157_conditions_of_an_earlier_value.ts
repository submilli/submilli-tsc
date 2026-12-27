// result: s1,A,n2,n2,[],[x],:,x:none,x:c,null,t,false,false,TRUE,closed false,opened true,shut false,t,t,undefined,t,kept x,none,stringx,d,dx,BA
// Conditions whose value tells less than TypeScript narrows by, each read
// tested by itself, and the narrowing that stays: the value of an `&&=` read
// elsewhere than as a branch's condition, of a chain of one and of a `??`
// past an `a && b` (row `and-assignment-narrowing`, O-210), a variable the
// condition assigns by a test of it (row `assigned-condition-old-value`,
// O-211), a `case` of a `switch (true)` that is truthy and not `true` (row
// `switch-true-truthy-case`, O-212) and a path a `case`'s test assigns (row
// `case-test-assignment`, I-906). PRF-035.
function size(x: string | number, from: boolean): string {
  let ok = from;
  const r = (ok &&= typeof x === "string");
  if (!r) { return typeof x === "string" ? "s" + String(x.length) : "n" + String(x + 1); }
  return x.toUpperCase();
}
function member(k0: "" | "x"): string {
  let k: "" | "x" = k0;
  if ((k &&= "x")?.includes("")) { return "[" + k + "]"; }
  return "none";
}
function past(a: "" | "x", c: string | null): string {
  const t = (a && c) ?? "none";
  return a + ":" + t;
}
function keep(x: string | number, b: boolean, c: boolean | null): string {
  let held: boolean | null = c;
  if ((b && held) ?? (held = typeof x === "string")) { return "t"; }
  return String(held);
}
function flip(open: boolean): string {
  let b: boolean = open;
  if (b = !b) { return String(b).toUpperCase(); }
  return "closed " + String(b);
}
interface Door { open: boolean }
function toggle(door: Door): string {
  if (door.open = !door.open) { return "opened " + String(door.open); }
  return "shut " + String(door.open);
}
function first(b: boolean, q: "x" | undefined): string {
  switch (true) {
    case !!(b || q): return "t";
    default: return typeof q;
  }
}
function loose(b: boolean, q: "x" | undefined): string {
  switch (true) {
    case (b || q): return "t";
    default: return q === undefined ? "none" : "kept " + q;
  }
}
interface O { s: "" | "x" | undefined }
function write(o: O, d: "" | "x" | undefined): string {
  switch (true) {
    case !o.s && !!(o.s = d): return typeof o.s + String(o.s);
    default: return "d" + String(o.s);
  }
}
function next(lines: string[]): string {
  let line: string | undefined;
  let all = "";
  while ((line = lines.pop()) !== undefined) { all += line.toUpperCase(); }
  return all;
}
function main(): string {
  const door: Door = { open: false };
  return [
    size("a", false), size("a", true), size(1, true), size(1, false),
    member(""), member("x"), past("", null), past("x", null), past("x", "c"),
    keep("a", false, null), keep("a", true, null), keep(1, true, null), keep(1, true, false),
    flip(false), flip(true), toggle(door), toggle(door),
    first(true, undefined), first(false, "x"), first(false, undefined),
    loose(true, "x"), loose(false, "x"), loose(false, undefined),
    write({ s: undefined }, "x"), write({ s: undefined }, ""), write({ s: "x" }, ""),
    next(["a", "b"]),
  ].join(",");
}

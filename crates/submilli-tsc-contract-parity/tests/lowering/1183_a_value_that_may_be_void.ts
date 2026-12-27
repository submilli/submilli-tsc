// result: none,s,3,-1,0,x,0,d,s!,void,s
// A function's result that states `undefined` where TypeScript would take
// `void` for it (row `void-member-narrowing`, O-254): the repair of each
// form, and what a value typed `void` still allows: a test for a primitive,
// a call that is not used. PRF-052.
type P = { x: number };
function or(f: () => string | undefined): string { return f() ?? "none"; }
function field(f: () => P | undefined): number {
  const o = f();
  if (o !== undefined) { return o.x; }
  return -1;
}
function truth(f: () => P | undefined): number {
  const o = f();
  return o ? o.x : 0;
}
function text(f: () => string | void): string {
  const v = f();
  return typeof v === "string" ? v : "void";
}
function chain(f: () => P | undefined): string { return String(f()?.x ?? "x"); }
function run(f: () => void): number { f(); return 0; }
function bang(f: () => string | undefined): string { return f()! + "!"; }
function pattern(f: () => { s?: string }): string { const { s = "d" } = f(); return s; }
function main(): string {
  return [
    or(() => undefined), or(() => "s"),
    String(field(() => ({ x: 3 }))), String(field(() => undefined)), String(truth(() => undefined)),
    chain(() => undefined), String(run(() => 5)), pattern(() => ({})), bang(() => "s"),
    text(() => {}), text(() => "s"),
  ].join(",");
}

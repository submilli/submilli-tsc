// result: d,none,e:7,-,rec:2,not,3
// A guard of `this` whose body proves it asserts a member that its class
// does not declare (I-373): where the guard is true, `this` is of a subclass
// that has it, whichever it is, so the read is that subclass's own property. And guards of
// untyped data whose tests say all of their type.
interface Tagged { tag: string }
class C {
  isTagged(): this is Tagged { return "tag" in this && typeof this.tag === "string"; }
  isCounted(): this is E { return this instanceof E; }
  t(): string { if (this.isTagged()) { return this.tag; } return "none"; }
  n(): string { return this.isCounted() ? "e:" + String(this.count) : "-"; }
}
class D extends C { tag = "d"; }
class E extends C { count = 7; }
function isRecord(v: unknown): v is Record<string, unknown> { return typeof v === "object" && v !== null; }
function keys(v: unknown): string { return isRecord(v) ? "rec:" + String(Object.keys(v).length) : "not"; }
function mustBeText(v: unknown): asserts v is string { if (typeof v !== "string") { throw new Error("no text"); } }
function length(v: unknown): number { mustBeText(v); return v.length; }
function main(): string {
  return [new D().t(), new C().t(), new E().n(), new C().n(), keys({ a: 1, b: 2 }), keys("s"), String(length("abc"))].join(",");
}

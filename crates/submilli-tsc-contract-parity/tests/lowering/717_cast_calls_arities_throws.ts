// throws: TypeError: ab
// A failing run in an argument past the member's parameters through a
// cast (INT-082, I-395, D-483): the arguments before it evaluated, the
// member never called.
let log = "";
function logged(): string { return log; }
function L<T>(tag: string, v: T): T { log += tag; return v; }
function boom(): string { throw new TypeError(logged()); }
class C { static n(x: number): number { log += "n"; return x; } }
function main(): number {
  return (C.n as (x: number, y?: string, z?: string) => number)(L("a", 1), L("b", "q"), boom());
}

// result: 0
// A member called through a cast whose arguments are not the member's
// (INT-082, I-395, D-483): more arguments than it takes, evaluated in order
// and not read; fewer than it requires, `undefined` for the rest; a member
// of no parameter; an array's spread into its fixed parameters; a tagged
// template's substitutions past its parameters. (A parameter of no
// `undefined` the call may leave out, row `cast-call-missing-argument`,
// is refused.)
let log = "";
function L<T>(tag: string, v: T): T { log += tag; return v; }
class C {
  static s = 2;
  static n(x: number): number { log += "n"; return this.s + x; }
  static z(): number { log += "z"; return this.s; }
  static u(x: number | undefined, y: number | undefined): number { return (x ?? 10) + (y ?? 100); }
  static t(s: readonly string[]): number { log += "t"; return s.length; }
}
class K { k = 5; n(x: number): number { log += "m"; return this.k + x; } }
function main(): number {
  if ((C.n as (x: number, y?: string) => number)(L("a", 1), L("b", "q")) !== 3 || log !== "abn") return 1;
  log = "";
  if ((C.z as (x: number) => number)(L("a", 1)) !== 2 || log !== "az") return 2;
  log = "";
  const k = new K();
  if ((L("r", k).n as (x: number, ...r: string[]) => number)(L("a", 1), L("b", "x"), L("c", "y")) !== 6 || log !== "rabcm") return 3;
  if ((C.u as (x?: number, y?: number) => number)() !== 110) return 4;
  if ((C.u as (x?: number, y?: number) => number)(1) !== 101) return 5;
  const one: number[] = [1];
  const none: number[] = [];
  if ((C.u as (...x: number[]) => number)(...one) !== 101) return 6;
  if ((C.u as (...x: number[]) => number)(...none) !== 110) return 7;
  log = "";
  if ((C.t as (s: readonly string[], ...r: number[]) => number)`a${L("a", 1)}b` !== 2 || log !== "at") return 8;
  return 0;
}

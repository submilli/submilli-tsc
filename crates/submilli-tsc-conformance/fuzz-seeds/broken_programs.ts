// Errors of each kind that the checker and the lowering go on past.
import { nothing } from "nowhere";
import missing, * as all from "./missing";
const a: number = "s"; let b: Nope<string>; const a = 2;
class A extends Nope { constructor() { this.x; super(1, 2); } get p(): string { return 1; } p = 3; static m() { return super.q; } }
class B extends B {} interface I extends I { x: I["y"] } type L = L[]; type M = { [K in M]: 1 };
function f(x, { y, ...z } = {}, ...[q, r]: number): x is string { return x.y.z(); }
for (const k of 5) k(); for (const k in nope) { break nolabel; }
const o = { a: 1, a: 2, ...null, [f]: f, get g() {}, __proto__: o };
f(...[1, 2], ...f); new f(); f`a${1}`; f<number>(1)!; o?.a = 1; delete a; [a, b] = o; ({ a, b } = [1]);
switch (a) { case "x": let b; case o: const b = 1; default: default: }
enum E { A = f(), B, C = "c" + 1, D = A | B, "E-F" = E.B } E.A = 1;
abstract class C { abstract m(); n: string; #p = this.#q; } new C();
if (a = 1) return; else yield; while (typeof b === "nope") { } function f() {} var f = this;
let u = (x) => x ? (y) => y.z : x; u(1)(2); const [c, [d], e = c] = new Map(); export = a; export default b;

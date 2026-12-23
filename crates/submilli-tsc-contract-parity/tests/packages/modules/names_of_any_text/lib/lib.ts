export class C {
  private secret: number = 1;
  static s: number = 3;
  read(): number { return this.secret; }
}
export { C as "C#D", C as "C.D" };
export interface I { x: number; }
export { I as "I#1", I as "I.1" };
class T { v: number = 4; private p: number = 1; get(): number { return this.p; } }
export type { T as "T#U" };
export function make(): T { return new T(); }
enum E { A = 1, B = 2 }
export { E as "E#1", E as "E.1" };
function gen<X>(x: X): X { return x; }
export { gen as "gen#1" };
function rest(...xs: number[]): number { return xs.length; }
export { rest as "rest#%1" };
type Fn<X> = (x: X) => X;
export { Fn as "Fn#1" };

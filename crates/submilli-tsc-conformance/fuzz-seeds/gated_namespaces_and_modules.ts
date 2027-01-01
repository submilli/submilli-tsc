// Namespaces, ambient declarations and overloads.
namespace Shapes {
  export namespace Inner { export const one = 1; export type One = typeof one; }
  export interface Box { w: number }
  export function box(w: number): Box { return { w }; }
  let hidden = Inner.one;
}
namespace Shapes { export class Round { constructor(public r: number) {} } }
import One = Shapes.Inner.One;
declare function outside(a: string): number;
declare const outer: { readonly [k: string]: One | undefined };
declare module "other" { export const a: number; export default a; }
declare global { interface Array<T> { second(): T } }
function over(a: string): string;
function over(a: number, b?: number): number;
function over(a: any, b?: any): any { return a ?? b; }
class Over { m(): void; m(a: number): number; m(a?: number): number | void { return a; } }
abstract class Based { abstract get a(): number; protected abstract b(): this; declare c: string; }
function main(): number { return Shapes.box(1).w + over(2) + new Shapes.Round(3).r + (outer.a ?? 0); }

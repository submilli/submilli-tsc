export type W<T> = Partial<T> & { x: number };
export function read<T extends object>(o: Readonly<T> & { x: number }): number { return o.x; }
export function make<T extends { a: number }>(t: T): Readonly<T> & { x: number } { return { ...t, x: 1 }; }
export interface Store<T extends object> { held: W<T>; set(w: W<T>): void }
export class Kept<T extends object> implements Store<T> {
  held: W<T>;
  constructor(w: W<T>) { this.held = w; }
  set(w: W<T>): void { this.held = w; }
}
export function cast<T extends object>(u: unknown): W<T> { return u as W<T>; }
export interface Texts<T extends { a: number }> { p: { [K in keyof T]: string } & { x: number } }
export interface Around<T extends { a: number }> { texts: Texts<T>[] }
export interface Slot<U> { v: U }
export interface Based<T> extends Slot<Partial<T> & { x: number }> { z: number }
export function rest<T extends { a: string }>(o: T) {
  const { a, ...others } = o;
  return { ...others, b: a };
}

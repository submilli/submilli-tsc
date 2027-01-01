// A package: its root, and the modules that it imports.
import { Shape, area as areaOf, type Named } from "./shapes";
import * as text from "./text";
import total, { count } from "./total";
export { join } from "./text";
export * from "./shapes";
export type { Named };

export interface Options { scale?: number; readonly names: string[] }
export const defaults: Options = { scale: 2, names: ["a"] };
export function run(shapes: Shape[], options: Options = defaults): string {
  const named: Named[] = shapes.map((s, i) => ({ name: options.names[i] ?? "none", area: areaOf(s) }));
  return text.join(named.map((n) => `${n.name}:${n.area * (options.scale ?? 1)}`)) + total(named) + count;
}
export default class Registry<T extends Named> {
  static made = 0;
  #items: Map<string, T> = new Map();
  add(item: T): this { this.#items.set(item.name, item); Registry.made++; return this; }
  get(name: string): T | undefined { return this.#items.get(name); }
}
//// module shapes
export type Shape = { kind: "circle"; r: number } | { kind: "box"; w: number; h: number };
export interface Named { name: string; area: number }
export enum Unit { Meter = "m", Foot = "ft" }
export function area(s: Shape): number {
  switch (s.kind) {
    case "circle": return s.r * s.r * 3;
    case "box": return s.w * s.h;
  }
}
//// module text
import type { Named } from "./shapes";
export const join = (parts: string[], by: string = ","): string => parts.join(by);
export function first<T extends Named>(items: readonly T[]): T | null { return items[0] ?? null; }
//// module total
import { first } from "./text";
import type { Named } from "./shapes";
export let count = 0;
export default (items: Named[]): number => { count += items.length; return first(items)?.area ?? 0; };

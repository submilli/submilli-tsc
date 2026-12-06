export { Shelf, Kind } from "./shelf";
export type { Label } from "./shelf";

/** The number of shelves a room holds. */
export const capacity: number = 3;

/**
 * Adds two numbers.
 * @param a the first
 * @param b the second
 * @returns their sum
 */
export function add(a: number, b: number): number {
  return a + b;
}

/** A thing with a name. */
export interface Named {
  /** The name. */
  name: string;
  /** Greets `who`. */
  greet(who: string): string;
}

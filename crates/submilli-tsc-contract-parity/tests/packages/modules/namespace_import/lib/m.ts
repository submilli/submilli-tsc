export const base: number = 40;
export let hits: number = 0;

export function add(a: number, b: number): number {
  hits = hits + 1;
  return a + b;
}

export enum Color {
  Red,
  Green,
}

export class Cell {
  static made: number = 0;
  value: number;

  constructor(value: number) {
    this.value = value;
    Cell.made = Cell.made + 1;
  }
}

export interface Sized {
  size: number;
}

export { twice as double } from "./twice";

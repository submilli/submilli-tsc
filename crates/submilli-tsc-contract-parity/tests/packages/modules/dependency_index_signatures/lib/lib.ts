export interface Values<T> {
  [key: string]: T;
}

export function make(): Values<number> {
  return { count: 1 };
}

export interface Point {
  x: number;
  [k: string]: number;
}

export function point(): Point {
  return { x: 1, y: 2 };
}

export class Base {
  x: number = 6;
}

export interface Over extends Base {
  label: string;
}

export function over(): Over {
  return { x: 7, label: "o" };
}

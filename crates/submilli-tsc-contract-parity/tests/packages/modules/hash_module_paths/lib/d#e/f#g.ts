import { f } from "../a";

export class C<T> {
  static s: number = 50;
  #value: T;

  constructor(value: T) {
    this.#value = value;
  }

  get value(): T {
    return this.#value;
  }

  static #count: number = 5;

  static count(): number {
    C.#count = C.#count + f();
    return C.#count;
  }
}

export interface Named {
  name: string;
}

export enum Level {
  Low,
  High = 7,
}

export function identity<T>(value: T): T {
  return value;
}

export function named(name: string): Named {
  interface Local extends Named {
    length: number;
  }
  const local: Local = { name, length: name.length };
  return { name: `${local.name}${local.length}` };
}

export const add = (n: number): ((m: number) => number) => (m: number) => n + m;

export interface Box<T = string> {
  value: T;
}

export class Pair<A = number, B = A> {
  a: A;
  b: B;

  constructor(a: A, b: B) {
    this.a = a;
    this.b = b;
  }
}

export function first<T = number>(xs: T[]): T | undefined {
  return xs[0];
}

export function boxed(): Box {
  return { value: "box" };
}

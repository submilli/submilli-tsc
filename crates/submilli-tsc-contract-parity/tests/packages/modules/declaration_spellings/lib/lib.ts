export interface I {
  m?(): number;
}

export function callI(i: I): number {
  return i.m?.() ?? -1;
}

export type T = `a-${string}`;

export function t(x: T): number {
  return x.length;
}

interface P {
  a: number;
  b: string;
}

export type Pk = Pick<P, "a">;

export function pk(): Pk {
  return { a: 9 };
}

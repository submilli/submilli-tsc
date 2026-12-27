export class C {
  private n: number = 3;
  get(): number {
    return this.n;
  }
}

export interface Both {
  x: number;
}

export const Both: Both = { x: 5 };

export enum E {
  P = 4,
}

export function f(): number {
  return 1;
}

export { f as "f-g" };

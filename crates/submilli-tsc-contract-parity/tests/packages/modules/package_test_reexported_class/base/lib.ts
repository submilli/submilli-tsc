export class C {
  static made: number = 0;
  static label(): string {
    return "base";
  }
  private n: number;
  constructor(n: number) {
    this.n = n;
    C.made = C.made + 1;
  }
  get(): number {
    return this.n;
  }
}

export interface Both {
  x: number;
}

export const Both: Both = { x: 3 };

export interface Plain {
  x: number;
}

export function double(n: number): number {
  return n * 2;
}

export let counter: number = 1;

export function step(): void {
  counter = counter + 1;
}

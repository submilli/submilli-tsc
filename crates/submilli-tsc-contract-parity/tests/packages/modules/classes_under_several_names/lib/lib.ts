export class C {
  private secret: number = 1;

  read(): number {
    return this.secret;
  }
}

export { C as D, C as Again };

class K {
  private q: number = 2;

  read(): number {
    return this.q;
  }
}

export { K as "the K", K as "a K" };
export type { K as "K type", K as KType };

export enum Level {
  Low = 3,
  High = 4,
}

export { Level as Rank, Level as "a level" };

export function make(): C {
  return new C();
}

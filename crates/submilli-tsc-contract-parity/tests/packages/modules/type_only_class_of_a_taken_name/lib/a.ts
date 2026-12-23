export class C {
  private p: string = "a";

  read(): string {
    return this.p;
  }
}

export enum Level {
  Low = 1,
}

export function first(): C {
  return new C();
}

export function low(): Level {
  return Level.Low;
}

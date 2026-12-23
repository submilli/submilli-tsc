export class C {
  private q: string = "b";

  read(): string {
    return this.q;
  }

  only(): string {
    return "only";
  }
}

export enum Level {
  Low = 7,
}

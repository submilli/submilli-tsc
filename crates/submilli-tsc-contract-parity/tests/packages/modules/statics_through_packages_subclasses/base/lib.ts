export class First {
  static s: number = 7;

  static readonly k: number = 2;

  static plain(): string {
    return "plain";
  }
}

export class Second extends First {
  static bump(): void {
    this.s += 1;
  }
}

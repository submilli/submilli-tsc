export class Shape {
  kind: string;

  constructor(kind: string) {
    this.kind = kind;
  }

  isRound(): this is Round {
    return this instanceof Round;
  }

  assertRound(): asserts this is Round {
    if (!(this instanceof Round)) {
      throw new Error("not round");
    }
  }
}

export class Round extends Shape {
  radius: number;

  constructor(radius: number) {
    super("round");
    this.radius = radius;
  }
}

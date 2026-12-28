import { Named, Unit } from "@test/base";

export { Empty, Named as Titled } from "@test/base";

export class Person extends Named {
  greet(): string {
    return super.greet() + "!";
  }
}

export abstract class Scaled extends Unit {
  factor: number = 3;
  area(): number {
    return super.area() * this.factor;
  }
}

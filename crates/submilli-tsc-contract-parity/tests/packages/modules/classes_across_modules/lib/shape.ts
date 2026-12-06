export class Shape {
  name: string;

  constructor(name: string) {
    this.name = name;
  }

  area(): number {
    return 0;
  }

  describe(): string {
    return this.name + ":" + this.area();
  }
}

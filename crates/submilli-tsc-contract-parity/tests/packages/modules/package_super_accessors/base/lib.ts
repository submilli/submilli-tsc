export class Base {
  v: number = 2;

  get g(): number {
    return this.v * 10;
  }

  set g(n: number) {
    this.v = n;
  }
}

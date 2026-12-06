export class Base {
  static label: string = "base";

  static describe(): string {
    return "I am " + this.label;
  }
}

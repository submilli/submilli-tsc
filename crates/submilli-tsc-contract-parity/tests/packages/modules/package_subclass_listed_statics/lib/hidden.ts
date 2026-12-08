export class Hidden {
  static hiddenCount: number = 100;

  static hidden(): string {
    return "hidden";
  }

  static named(): string {
    return "named " + this.tag;
  }

  static tag: string = "hidden-tag";
}

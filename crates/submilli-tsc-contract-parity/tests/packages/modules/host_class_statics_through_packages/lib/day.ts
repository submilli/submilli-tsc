export class Day extends Temporal.PlainDate {
  static parsed(text: string): number {
    return this.from(text).day;
  }
}

export class Pattern extends RegExp {}

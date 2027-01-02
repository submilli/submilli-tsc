export class B {
  static count(...r: string[]): number {
    return r.length;
  }
  static text(x: string, ...r: string[]): string {
    return `${x}|${r.length}|${r}`;
  }
}

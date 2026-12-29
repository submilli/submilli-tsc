// result: 1:0 1:1 / 0 1 2 3 / 0:0 5:1 / 1:0 1:1 / 1 2 / 2 3
// A spread of a tuple of optional elements that ends the arguments, where
// the rest parameter takes each shorter run of them (row
// `optional-spread-last`, O-583): it holds the elements there are.
function pair(a: number, ...xs: [] | [number | undefined] | [string, string]): string {
  return `${a}:${xs.length}`;
}
function three(...xs: [] | [number | undefined] | [number | undefined, number | undefined] | [number | undefined, number | undefined, number | undefined]): number {
  return xs.length;
}
function list(a = 0, ...xs: (number | undefined)[]): string {
  return `${a}:${xs.length}`;
}
class Held {
  text: string;
  constructor(a: number, ...xs: [number?]) {
    this.text = `${a}:${xs.length}`;
  }
}
function counted<T extends readonly (number | undefined)[]>(xs: T, ...ys: [] | [number | undefined]): number {
  return xs.length + ys.length;
}
function known(...xs: [number, number] | [number, number, number | undefined]): number {
  return xs.length;
}
function main(): string {
  const short: [number, number?] = [1];
  const long: [number, number?] = [1, 2];
  const none: [number?, number?, number?] = [];
  const one: [number?, number?, number?] = [1];
  const two: [number?, number?, number?] = [1, 2];
  const all: [number?, number?, number?] = [1, 2, 3];
  const empty: [number?, number?] = [];
  const five: [number?, number?] = [5, 6];
  const ends: [number?] = [];
  const end: [number?] = [4];
  const fixed: [number] = [1];
  return [
    `${pair(...short)} ${pair(...long)}`,
    [three(...none), three(...one), three(...two), three(...all)].join(" "),
    `${list(...empty)} ${list(...five)}`,
    `${new Held(...short).text} ${new Held(...long).text}`,
    `${counted([1], ...ends)} ${counted([1], ...end)}`,
    `${known(...fixed, ...short)} ${known(...fixed, ...long)}`,
  ].join(" / ");
}

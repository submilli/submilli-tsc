export interface Point {
  x: number;
}

export let moves: number = 0;

export class Mover {
  static made: number = 3;

  static make(): Mover {
    Mover.made = Mover.made + 1;
    return new Mover();
  }

  by(n: number): number {
    return n * 2;
  }
}

export function origin(): number {
  return 41;
}

export function step(): void {
  moves = moves + 1;
}

function other(): string {
  return "other";
}

interface Pair {
  left: number;
}

export { other as "origin#1", Pair as "Pair#1" };

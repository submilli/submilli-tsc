export interface Point {
  x: number;
}

export let moves: number = 0;

export function origin(): number {
  return 41;
}

export function step(): void {
  moves = moves + 1;
}

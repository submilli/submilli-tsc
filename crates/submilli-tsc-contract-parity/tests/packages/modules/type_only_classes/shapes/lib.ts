class Hidden {
  y: number = 3;
}

export class Point {
  x: number;

  constructor(x: number) {
    this.x = x;
  }
}

export enum Kind {
  A = 1,
  B = 2,
}

export type { Hidden };
export type { Point as PointType, Kind as KindType };

export function make(): Hidden {
  return new Hidden();
}

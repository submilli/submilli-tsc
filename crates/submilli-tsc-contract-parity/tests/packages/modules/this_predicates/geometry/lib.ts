import { Shape } from "@test/shapes";

export function radiusOf(shape: Shape): number {
  if (shape.isRound()) {
    return shape.radius;
  }
  return 0;
}

export function forcedRadius(shape: Shape): number {
  shape.assertRound();
  return shape.radius;
}

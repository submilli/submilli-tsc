let hits: number = 0;

interface Shape {
  size: number;
}

type Size = number;

class Box implements Shape {
  size: Size;

  constructor(size: Size) {
    this.size = size;
  }
}

function make(): Box {
  hits = hits + 1;
  return new Box(1 * hits);
}

export function run_a(): number {
  make();
  const shape: Shape = make();
  return shape.size;
}

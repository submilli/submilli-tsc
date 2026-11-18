// result: 0
// A type that a closure or a nested function declares is lifted as a
// block's is, and an enum of a block that a nested function of the block
// reads (the function is created after the enum's declaration; INT-021,
// I-127).
function make<T>(v: T): () => T[] {
  return () => {
    type Box = { items: T[] };
    const box: Box = { items: [v, v] };
    return box.items;
  };
}
function main(): number {
  const area = (w: number, h: number): number => {
    interface Size {
      w: number;
      h: number;
    }
    const size: Size = { w, h };
    return size.w * size.h;
  };
  if (area(2, 3) !== 6) return 1;
  function color(): number {
    enum Color {
      Red = 1,
      Green = 2,
    }
    const pick = (): Color => Color.Green;
    return pick();
  }
  if (color() !== 2) return 2;
  if (make("a")().length !== 2 || make(1)()[1] !== 1) return 3;
  function level(): number {
    return Level.High;
  }
  enum Level {
    Low,
    High,
  }
  if (level() !== 1) return 4;
  return 0;
}

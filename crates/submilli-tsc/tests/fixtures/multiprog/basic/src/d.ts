interface Size {
  width: number;
  height: number;
}

export function area(size: Size): number {
  return size.width * size.height;
}

export const unit: Size = { width: 1, height: "1" };

export class Item<T> {
  id: T;
  constructor(v: T) {
    this.id = v;
  }
}

/** Fixed-capacity object pool: `take` returns null once `cap` items are live. */
export class Pool<T> {
  private readonly free: T[] = [];
  private made = 0;
  private inUse = 0;
  constructor(private readonly make: () => T, private readonly cap: number) {}

  /** A free item (made lazily), or null when the pool is exhausted. */
  take(): T | null {
    let item = this.free.pop();
    if (item === undefined) {
      if (this.made >= this.cap) return null;
      item = this.make();
      this.made++;
    }
    this.inUse++;
    return item;
  }

  /** Returns an item for reuse. */
  release(item: T): void {
    this.free.push(item);
    this.inUse--;
  }

  get live(): number {
    return this.inUse;
  }
}

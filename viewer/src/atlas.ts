/** Pixels a page is wide and high. */
export const PAGE = 4096;

export interface Placed {
  page: number;
  x: number;
  y: number;
}

type Shelf = Placed & { height: number };

/** Finds room for images on square pages, in shelves of about their height. */
export class Shelves {
  private readonly shelves: Shelf[] = [];
  /** per page, the height its shelves take */
  private readonly filled: number[] = [];

  place(width: number, height: number): Placed {
    if (width > PAGE || height > PAGE) throw new Error(`An image of ${width} x ${height} pixels doesn't fit a page.`);
    let shelf = this.shelves.find((s) => s.height >= height && s.height <= height * 1.5 && s.x + width <= PAGE);
    if (!shelf) {
      let page = this.filled.findIndex((used) => used + height <= PAGE);
      if (page < 0) page = this.filled.push(0) - 1;
      shelf = { page, x: 0, y: this.filled[page]!, height };
      this.filled[page]! += height;
      this.shelves.push(shelf);
    }
    const placed = { page: shelf.page, x: shelf.x, y: shelf.y };
    shelf.x += width;
    return placed;
  }
}

/** Where an image is, and its number in the order they were added; -1 for what is always there. */
export interface Located extends Placed {
  order: number;
}

export interface Image extends Placed {
  bitmap: ImageBitmap;
}

/** The images of the parts loaded so far. Each Batch copies the new ones to the graphics card. */
export class Atlas {
  readonly images: Image[] = [];
  readonly white: Located;
  private readonly shelves = new Shelves();

  constructor() {
    this.white = { ...this.shelves.place(8, 8), order: -1 };
  }

  add(bitmap: ImageBitmap): Located {
    const placed = this.shelves.place(bitmap.width, bitmap.height);
    const order = this.images.push({ ...placed, bitmap }) - 1;
    return { ...placed, order };
  }
}

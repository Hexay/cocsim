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

  /** At even places, so that a page can be kept at half its size. */
  place(wide: number, high: number): Placed {
    const [width, height] = [wide + (wide % 2), high + (high % 2)];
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

interface Image extends Placed {
  file: Blob;
  /** null once it was copied: open images take far more memory than their files */
  bitmap: ImageBitmap | null;
  opening: boolean;
  /** the file is at half the size of its place */
  halved: boolean;
}

/** Images opened at a time for a canvas that comes after they were released. */
const AHEAD = 6;

/** Its colors are already multiplied by its alpha. */
const openImage = (file: Blob) => createImageBitmap(file, { premultiplyAlpha: "none", colorSpaceConversion: "none" });

/** The images of the parts loaded so far. Each Batch copies the new ones to the graphics card. */
export class Atlas {
  readonly images: Image[] = [];
  readonly white: Located;
  private readonly shelves = new Shelves();

  /** `half`: its pages are kept at half their size. */
  constructor(readonly half: boolean) {
    this.white = { ...this.shelves.place(8, 8), order: -1 };
  }

  /** `whole`: the size of the image that `file` shows at half of it. */
  async add(file: Blob, whole?: readonly [number, number]): Promise<Located> {
    const bitmap = await openImage(file);
    const placed = this.shelves.place(...(whole ?? [bitmap.width, bitmap.height] as const));
    const order = this.images.push({ ...placed, file, bitmap, opening: false, halved: whole !== undefined }) - 1;
    return { ...placed, order };
  }

  /** The image to copy, or null while it is opened again. */
  take(order: number): ImageBitmap | null {
    const { bitmap } = this.images[order]!;
    if (!bitmap) for (const image of this.images.slice(order, order + AHEAD)) void this.reopen(image);
    return bitmap;
  }

  release(order: number) {
    const image = this.images[order]!;
    image.bitmap?.close();
    image.bitmap = null;
  }

  private async reopen(image: Image) {
    if (image.bitmap || image.opening) return;
    image.opening = true;
    image.bitmap = await openImage(image.file).finally(() => { image.opening = false; });
  }
}

/** Pixels per pixel of the page: more is hard to see on a phone, and makes every frame cost more. */
const MOST = 2;
/** Shorter side, in the page's pixels, of touch screens on which the art always shows at half its size or less. */
const SMALL = 600;

export const pixelRatio = () => Math.min(window.devicePixelRatio || 1, MOST);

/** Whether to keep the art at half its size, which takes a quarter of the memory. */
export const isSmall = () => window.matchMedia("(pointer: coarse)").matches && Math.min(window.screen.width, window.screen.height) < SMALL;

/** Whether edges need smoothing: on a dense screen they don't. */
export const isCoarse = () => pixelRatio() < MOST;

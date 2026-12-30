const FRAMES = 30;
const FORMATS = [
  { type: "video/mp4;codecs=avc1.640033,mp4a.40.2", ending: "mp4" },
  { type: "video/mp4;codecs=avc1.640033,opus", ending: "mp4" },
  { type: "video/webm;codecs=vp9,opus", ending: "webm" },
  { type: "video/webm", ending: "webm" },
];

/** Films the canvases inside `stage`, each with a caption, and `sounds`, until it is stopped. */
export function film(stage: HTMLElement, captions: () => string[], sounds: MediaStreamTrack[]) {
  const format = FORMATS.find((f) => MediaRecorder.isTypeSupported(f.type));
  if (!format) throw new Error("This browser can't record video.");
  const [canvas, ratio, whole] = [document.createElement("canvas"), window.devicePixelRatio || 1, stage.getBoundingClientRect()];
  // video formats want even sizes
  [canvas.width, canvas.height] = [Math.floor((whole.width * ratio) / 2) * 2, Math.floor((whole.height * ratio) / 2) * 2];
  const g = canvas.getContext("2d")!;
  const recorder = new MediaRecorder(new MediaStream([...canvas.captureStream(FRAMES).getTracks(), ...sounds]), { mimeType: format.type, videoBitsPerSecond: 12_000_000 });
  const parts: Blob[] = [];
  recorder.ondataavailable = (e) => parts.push(e.data);
  let handle = 0;
  const draw = () => {
    const corner = stage.getBoundingClientRect();
    const texts = captions();
    for (const layer of stage.querySelectorAll("canvas")) {
      const box = layer.getBoundingClientRect();
      g.drawImage(layer, (box.left - corner.left) * ratio, (box.top - corner.top) * ratio, box.width * ratio, box.height * ratio);
    }
    g.font = `700 ${22 * ratio}px system-ui, sans-serif`;
    [g.strokeStyle, g.fillStyle, g.lineWidth] = ["#000a", "#fff", 5 * ratio];
    texts.forEach((text, i) => {
      const [x, y] = [(i * canvas.width) / texts.length + 18 * ratio, 36 * ratio];
      g.strokeText(text, x, y);
      g.fillText(text, x, y);
    });
    handle = requestAnimationFrame(draw);
  };
  draw();
  recorder.start(1000);
  return {
    stop: () => new Promise<{ file: Blob; name: string }>((done) => {
      recorder.onstop = () => {
        cancelAnimationFrame(handle);
        done({ file: new Blob(parts, { type: format.type }), name: `battle.${format.ending}` });
      };
      recorder.stop();
    }),
  };
}

export function save(file: Blob, name: string) {
  const link = document.createElement("a");
  link.href = URL.createObjectURL(file);
  link.download = name;
  link.click();
  URL.revokeObjectURL(link.href);
}

import type { ArtStatus } from "./api";

interface ArtOfferProps {
  status: ArtStatus;
  onChange: (what: "start" | "stop") => void;
}

const SIZE = "380 MB to download and 2.1 GB on disk";

/** The download of the game's art, until it is there. */
export function ArtOffer({ status, onChange }: ArtOfferProps) {
  if (status.type === "ready") return null;
  if (status.type === "running") {
    return (
      <section className="offer" aria-label="The game's art">
        <div>
          <strong>{status.doing} ({Math.floor(status.share * 100)}%)</strong>
          <progress value={status.share} aria-label="Download" />
          <p>{SIZE}. The pictures and sounds are Supercell's, for your own use only. You can attack meanwhile; the art appears by itself.</p>
        </div>
        <button type="button" onClick={() => onChange("stop")}>Stop</button>
      </section>
    );
  }
  if (status.type === "unavailable") {
    return (
      <section className="offer" aria-label="The game's art">
        <div>
          <strong>See battles as the game draws them</strong>
          <p>This needs a few more packages. Run <code>pip install ".[viewer]"</code> in cocsim's folder and start the viewer again.</p>
        </div>
      </section>
    );
  }
  const again = status.type === "failed" || status.begun;
  return (
    <section className="offer" aria-label="The game's art">
      <div>
        <strong>See battles as the game draws them</strong>
        {status.type === "failed" && <p role="alert">The download stopped: {status.error}</p>}
        <p>
          {again ? "It goes on where it was." : `${SIZE}. It takes a minute or two.`}
          {" "}The pictures and sounds are Supercell's, for your own use only.
        </p>
      </div>
      <button type="button" onClick={() => onChange("start")}>{again ? "Continue download" : "Download"}</button>
    </section>
  );
}

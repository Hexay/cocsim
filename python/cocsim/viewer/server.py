"""The viewer's local web server: cocsim view, or python -m cocsim.viewer.server [--checkpoint POLICY.pt] [--port 8790] [--no-art]

GET  /api/menu                                          -> service.Games.menu
POST /api/start    {"village", "attacker", "choice", "mind", "seed"}
                                                        -> {"id", "layout", "frames", "decisions", "taps", "over"}
POST /api/watch    {"name"}                             -> as start, a recorded battle
POST /api/play     {"name", "replay"}                   -> as start, a replay document
POST /api/advance  {"id", "until", "frames", "decisions"} -> {"frames", "decisions", "taps", "over"}, the new ones
POST /api/tap      {"id", "kind", "x", "y"}             -> {"refused", "taps"}
POST /api/edit     {"id", "taps": [{"sub", "kind", "where"}]} -> as start, the battle with these taps
POST /api/fork     {"id", "sub", "mind"}                -> as start
POST /api/village  {"type", ...} (shelves.Shelves.village) -> {"name", "base"}
POST /api/things   {"townHall"}                         -> {"things": village.things, "guards": guards.offered}
POST /api/save     {"shelf", "name", "value"}           -> as menu; shelf "villages": a base, "armies": {"attacker", "choice"}
POST /api/delete   {"shelf", "name"}                    -> as menu
POST /api/readlink {"link"}                             -> {"choice"}
POST /api/writelink {"choice"}                          -> {"link"}
GET  /api/art                                           -> art_download.ArtDownload.status
POST /api/art      {"do": "start" or "stop"}            -> the same
GET  /api/replay/<id>                                   -> the battle as a replay document
GET  /art/<file>                                        -> the downloaded art (cocsim.art), 404 without it

Errors are {"error": text} with status 400, 404 or 500. Only this machine can connect."""
import argparse
import contextlib
import json
import mimetypes
import os
import webbrowser
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import unquote

from cocsim import Unsupported
from cocsim.viewer.service import Games

ART = "/art/"
STATIC = Path(__file__).with_name("static")
PORT = 8790
HOSTS = ("127.0.0.1", "localhost")
LARGEST = 1_000_000    # bytes of a request; a recorded battle has 100,000

ROUTES = {
    "/api/start": lambda games, q: games.start(q["village"], int(q["attacker"]), q["choice"], q["mind"], int(q["seed"])),
    "/api/watch": lambda games, q: games.watch(q["name"]),
    "/api/play": lambda games, q: games.play(q["name"], q["replay"]),
    "/api/advance": lambda games, q: games.advance(int(q["id"]), int(q["until"]), int(q["frames"]), int(q["decisions"])),
    "/api/tap": lambda games, q: games.tap(int(q["id"]), int(q["kind"]), int(q["x"]), int(q["y"])),
    "/api/edit": lambda games, q: games.edit(int(q["id"]), q["taps"]),
    "/api/fork": lambda games, q: games.fork(int(q["id"]), int(q["sub"]), q["mind"]),
    "/api/village": lambda games, q: games.shelves.village(q),
    "/api/things": lambda games, q: games.shelves.things(int(q["townHall"])),
    "/api/save": lambda games, q: games.save(q["shelf"], q["name"], q["value"]),
    "/api/delete": lambda games, q: games.delete(q["shelf"], q["name"]),
    "/api/art": lambda games, q: games.art_download.change(q["do"]),
    "/api/readlink": lambda games, q: games.shelves.read_link(q["link"]),
    "/api/writelink": lambda games, q: games.shelves.write_link(q["choice"]),
}


class Handler(BaseHTTPRequestHandler):
    games: Games
    protocol_version = "HTTP/1.1"       # keeps connections open
    disable_nagle_algorithm = True      # or a reply's second packet waits for the first one's receipt

    def _send(self, status, body, kind="application/json", **headers):
        self.send_response(status)
        for name, value in {"Content-Type": kind, "Content-Length": len(body), "Cache-Control": "no-store", **headers}.items():
            self.send_header(name, str(value))
        if self.close_connection:
            self.send_header("Connection", "close")
        with contextlib.suppress(ConnectionError):      # the page was closed or reloaded
            self.end_headers()
            self.wfile.write(body)

    def _json(self, status, value):
        self._send(status, json.dumps(value).encode())

    def _answer(self, make):
        try:
            self._json(200, make())
        except KeyError as e:
            self._json(404, {"error": "not found: %s" % e})
        except (ValueError, IndexError, TypeError) as e:
            self._json(400, {"error": str(e)})
        except Unsupported as e:
            self._json(500, {"error": "cocsim cannot play this battle exactly: %s" % e})

    def _local(self):
        """Refuses other sites' pages that reach this server through a name of their own."""
        if self.headers.get("Host", "").rsplit(":", 1)[0] in HOSTS:
            return True
        self._json(400, {"error": "unknown host"})
        return False

    def _file(self, file, lasting):
        """A file, or only word that the browser's copy is still right. `lasting`: its name changes when its contents do."""
        about = file.stat()
        headers = {"ETag": '"%x-%x"' % (about.st_mtime_ns, about.st_size),
                   "Cache-Control": "max-age=31536000, immutable" if lasting else "no-cache"}
        if self.headers.get("If-None-Match") == headers["ETag"]:
            return self._send(304, b"", **headers)
        self._send(200, file.read_bytes(), mimetypes.guess_type(file.name)[0] or "application/octet-stream", **headers)

    def do_POST(self):
        self.close_connection = True        # unless the body is read, it would be taken for the next request
        if not self._local():
            return
        size = int(self.headers.get("Content-Length") or 0)
        if self.path not in ROUTES or size > LARGEST or self.headers.get_content_type() != "application/json":
            return self._json(400, {"error": "bad request"})
        self.close_connection = False
        body = self.rfile.read(size)
        self._answer(lambda: ROUTES[self.path](self.games, json.loads(body)))

    def do_GET(self):
        if not self._local():
            return
        if self.path == "/api/menu":
            return self._answer(self.games.menu)
        if self.path == "/api/art":
            return self._answer(self.games.art_download.status)
        if self.path.startswith("/api/replay/"):
            return self._answer(lambda: json.loads(self.games.replay(int(self.path.rsplit("/", 1)[1]))))
        path = unquote(self.path.split("?")[0])
        folder, name = (self.games.art, path[len(ART):]) if path.startswith(ART) else (STATIC, path.lstrip("/") or "index.html")
        file = (folder / name).resolve()
        if not file.is_relative_to(folder.resolve()) or not file.is_file():
            return self._json(404, {"error": "not found"})
        self._file(file, name.startswith("assets/") if folder is STATIC else "?v=" in self.path)

    def log_message(self, *args):
        pass


class Server(ThreadingHTTPServer):
    allow_reuse_address = os.name != "nt"     # Windows would let two servers share a port


def serve(checkpoint: Path | None = None, port: int = PORT, browser: bool = False, art: bool = True):
    """Runs until it is interrupted. `browser`: opens the page; `art`: downloads the game's art if it is missing."""
    server = Server(("127.0.0.1", port), Handler)
    Handler.games = Games(checkpoint)
    downloads = Handler.games.art_download.prepare(art)
    address = "http://127.0.0.1:%d" % port      # on Windows, "localhost" costs every new connection 0.2 s
    print("cocsim viewer: %s (Ctrl+C stops it)" % address, flush=True)
    if downloads:
        print("downloading the game's art (380 MB, 2.1 GB on disk); stop it in the viewer, or use --no-art", flush=True)
    if browser:
        webbrowser.open(address)
    with contextlib.suppress(KeyboardInterrupt):
        server.serve_forever()


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--checkpoint", type=Path, help="a trained policy to watch")
    ap.add_argument("--port", type=int, default=PORT)
    ap.add_argument("--no-art", action="store_true", help="don't download the game's art")
    a = ap.parse_args()
    serve(a.checkpoint, a.port, art=not a.no_art)


if __name__ == "__main__":
    main()

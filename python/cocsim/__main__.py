"""cocsim view | fetch | run | split | export"""
import argparse
import gzip
import json
import sys
from pathlib import Path

from cocsim import DEFAULT_VERSION, MissingTables, Simulator, Unsupported, content, fetch
from cocsim.export import export


def _load(path):
    raw = Path(path).read_bytes()
    return json.loads(gzip.decompress(raw) if raw[:2] == b"\x1f\x8b" else raw)


def _run(args):
    sim, failed = Simulator(args.version), False
    for path in args.files:
        try:
            r = sim.run(_load(path), trace=args.trace)
        except (Unsupported, NotImplementedError) as e:
            failed = True
            print("%s: unsupported: %s" % (path, e), file=sys.stderr)
            continue
        if args.json:
            print(json.dumps({"file": path, **r.raw}))
        else:
            print("%s: %d stars, %d%%, %.1f s (%s)" % (path, r.stars, r.percent, r.seconds, r.ended_by))
    return int(failed)


def _view(args):
    try:
        from cocsim.viewer.server import serve
    except ModuleNotFoundError as e:
        raise ValueError("the viewer needs %s; install cocsim with [viewer], as the README shows" % e.name) from e
    if not (content.folder(DEFAULT_VERSION) / "logic").is_dir():
        print("downloading the game's tables, once (4 MB)", flush=True)
        fetch()
    try:
        serve(args.checkpoint, args.port, not args.no_browser, not args.no_art)
    except OSError as e:
        raise ValueError("port %d can't be used (%s); try --port %d" % (args.port, e.strerror, args.port + 1)) from e


def main():
    ap = argparse.ArgumentParser(prog="cocsim", description="Deterministic Clash of Clans battle simulator")
    sub = ap.add_subparsers(dest="command", required=True)
    p = sub.add_parser("view", help="attack, watch and build villages in the browser")
    p.add_argument("--port", type=int, default=8790)
    p.add_argument("--no-browser", action="store_true", help="only print the address")
    p.add_argument("--no-art", action="store_true", help="don't download the game's art (380 MB, 2.1 GB on disk)")
    p.add_argument("--checkpoint", type=Path, help="a trained policy to watch")
    p = sub.add_parser("fetch", help="download a content version's tables")
    p.add_argument("version", nargs="?", default=DEFAULT_VERSION)
    p.add_argument("--fingerprint", help="of a version cocsim does not know")
    p.add_argument("--force", action="store_true", help="download again")
    p = sub.add_parser("run", help="play scenarios or replay documents (JSON, may be gzipped)")
    p.add_argument("files", nargs="+")
    p.add_argument("--version", default=DEFAULT_VERSION, help="content version (default %(default)s)")
    p.add_argument("--json", action="store_true", help="print the whole result")
    p.add_argument("--trace", action="store_true", help="with --json: every unit and building over time")
    p = sub.add_parser("split", help="turn a replay document into a scenario")
    p.add_argument("file")
    p.add_argument("--version", default=DEFAULT_VERSION)
    p = sub.add_parser("export", help="write a battle and the tables as the engine's own input files")
    p.add_argument("file")
    p.add_argument("folder", type=Path)
    p.add_argument("--version", default=DEFAULT_VERSION)
    args = ap.parse_args()
    try:
        if args.command == "view":
            _view(args)
        elif args.command == "fetch":
            print(fetch(args.version, args.fingerprint, args.force))
        elif args.command == "export":
            print(export(Simulator(args.version), _load(args.file), args.folder, Path(args.file).name.split(".")[0]))
        elif args.command == "split":
            json.dump(Simulator(args.version).scenario(_load(args.file)), sys.stdout, indent=1)
        else:
            return _run(args)
    except (MissingTables, ValueError) as e:
        print("cocsim: %s" % e, file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())

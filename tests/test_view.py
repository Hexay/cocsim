"""The command that opens the viewer."""
import json
import socket
import subprocess
import sys
import urllib.request

import pytest

pytest.importorskip("gymnasium")


def free_port():
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


def view(port):
    return subprocess.Popen([sys.executable, "-m", "cocsim", "view", "--no-browser", "--port", str(port)],
                            stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)


def test_view_serves_the_page_and_says_when_its_port_is_taken(simulator):
    port = free_port()
    first = view(port)
    try:
        assert "http://localhost:%d" % port in first.stdout.readline()
        with urllib.request.urlopen("http://localhost:%d/" % port) as page:
            assert b"<div id=\"root\">" in page.read()
        with urllib.request.urlopen("http://localhost:%d/api/menu" % port) as menu:
            assert json.load(menu)["rosters"]
        second = view(port)
        assert "try --port %d" % (port + 1) in second.communicate(timeout=60)[0] and second.returncode == 1
    finally:
        first.kill()
        first.communicate()

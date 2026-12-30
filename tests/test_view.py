"""The command that opens the viewer."""
import http.client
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
        assert "http://127.0.0.1:%d" % port in first.stdout.readline()
        with urllib.request.urlopen("http://127.0.0.1:%d/" % port) as page:
            assert b"<div id=\"root\">" in page.read()
        with urllib.request.urlopen("http://127.0.0.1:%d/api/menu" % port) as menu:
            assert json.load(menu)["rosters"]
        second = view(port)
        assert "try --port %d" % (port + 1) in second.communicate(timeout=60)[0] and second.returncode == 1
    finally:
        first.kill()
        first.communicate()


def test_a_connection_stays_open_and_unchanged_files_are_not_sent_again(simulator):
    port = free_port()
    server = view(port)
    try:
        server.stdout.readline()
        connection = http.client.HTTPConnection("127.0.0.1", port, timeout=10)

        def ask(method, path, **headers):
            connection.request(method, path, "{}" if method == "POST" else None, headers)
            reply = connection.getresponse()
            return reply, reply.read()

        page, body = ask("GET", "/")
        socket_used = connection.sock
        again, nothing = ask("GET", "/", **{"If-None-Match": page.headers["ETag"]})
        assert body and (again.status, nothing) == (304, b"") and connection.sock is socket_used
        assert ask("GET", "/", **{"If-None-Match": '"old"'})[1] == body
        assert ask("POST", "/api/nothing")[0].status == 400
        assert ask("GET", "/api/menu")[0].headers["Cache-Control"] == "no-store"
    finally:
        server.kill()
        server.communicate()

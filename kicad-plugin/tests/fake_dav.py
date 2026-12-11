# SPDX-FileCopyrightText: 2026 ElageR contributors
# SPDX-License-Identifier: AGPL-3.0-only
"""In-memory WebDAV server on an ephemeral 127.0.0.1 port, for the tests.

Implements PROPFIND (Depth 0/1), GET, PUT, MKCOL, DELETE with strong ETags
and If-Match / If-None-Match, HTTP Basic, and a set of paths refused with 403.
It deliberately does *not* hide dot-files, so the client's own skip rules
are tested.
"""

from __future__ import annotations

import base64
import threading
from email.utils import formatdate
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from typing import Callable, Dict, List, Optional, Set, Tuple
from urllib.parse import quote, unquote, urlsplit
from xml.sax.saxutils import escape


class Store:
    def __init__(self) -> None:
        self.files: Dict[str, Tuple[bytes, str, float]] = {}  # path -> (data, etag, mtime)
        self.dirs: Set[str] = {"/dav"}
        self.counter = 0
        self.lock = threading.RLock()

    def _etag(self) -> str:
        self.counter += 1
        return f'"e{self.counter}"'

    def mkdirs(self, path: str) -> None:
        parts = path.strip("/").split("/")
        for i in range(1, len(parts) + 1):
            self.dirs.add("/" + "/".join(parts[:i]))

    def put(self, path: str, data: bytes) -> str:
        """Set a file directly (as another user would), parents created."""
        with self.lock:
            self.mkdirs(path.rsplit("/", 1)[0])
            etag = self._etag()
            self.counter_mtime = 1_765_000_000.0 + self.counter
            self.files[path] = (data, etag, self.counter_mtime)
            return etag

    def etag(self, path: str) -> Optional[str]:
        f = self.files.get(path)
        return f[1] if f else None

    def data(self, path: str) -> Optional[bytes]:
        f = self.files.get(path)
        return f[0] if f else None

    def children(self, d: str) -> List[str]:
        pre = d.rstrip("/") + "/"
        out = set()
        for p in list(self.files) + list(self.dirs):
            if p.startswith(pre) and p != d:
                out.add(pre + p[len(pre):].split("/")[0])
        return sorted(out)


class FakeDav:
    def __init__(self, user: str = "anna", password: str = "geheim") -> None:
        self.store = Store()
        self.user = user
        self.password = password
        self.forbidden: Set[str] = set()  # paths (and everything below) refused with 403 on write
        self.log: List[Tuple[str, str, Dict[str, str]]] = []
        self.before: Optional[Callable[[str, str], None]] = None  # hook(method, path) before handling
        self.put_etag = True  # send the ETag with the PUT response (dav-server does)
        self.fail_get: Set[str] = set()  # paths answered with 500 on GET
        fake = self

        class Handler(BaseHTTPRequestHandler):
            protocol_version = "HTTP/1.1"

            def log_message(self, *a):  # quiet
                pass

            def _path(self) -> str:
                p = unquote(urlsplit(self.path).path)
                return p.rstrip("/") if len(p) > 1 else p

            def _send(self, code: int, body: bytes = b"", headers: Optional[Dict[str, str]] = None) -> None:
                self.send_response(code)
                for k, v in (headers or {}).items():
                    self.send_header(k, v)
                self.send_header("Content-Length", str(len(body)))
                self.end_headers()
                if self.command != "HEAD":
                    self.wfile.write(body)

            def _body(self) -> bytes:
                n = int(self.headers.get("Content-Length") or 0)
                return self.rfile.read(n) if n else b""

            def _auth_ok(self) -> bool:
                h = self.headers.get("Authorization", "")
                if not h.startswith("Basic "):
                    return False
                u, _, p = base64.b64decode(h[6:]).decode().partition(":")
                return u == fake.user and p == fake.password

            def _begin(self) -> Optional[str]:
                body = self._body()
                path = self._path()
                self.log_entry = (self.command, path, dict(self.headers))
                fake.log.append(self.log_entry)
                self.req_body = body
                if not self._auth_ok():
                    self._send(401, b"Anmeldung erforderlich", {"WWW-Authenticate": 'Basic realm="ElageR"'})
                    return None
                if fake.before:
                    fake.before(self.command, path)
                return path

            def _forbidden(self, path: str) -> bool:
                return any(path == f or path.startswith(f + "/") for f in fake.forbidden)

            def _precondition(self, path: str) -> bool:
                cur = fake.store.etag(path)
                im = self.headers.get("If-Match")
                if im is not None:
                    if im.strip() == "*":
                        if cur is None:
                            return False
                    elif cur is None or cur not in [t.strip() for t in im.split(",")]:
                        return False
                inm = self.headers.get("If-None-Match")
                if inm is not None and inm.strip() == "*" and (cur is not None or path in fake.store.dirs):
                    return False
                return True

            def do_PROPFIND(self):
                path = self._begin()
                if path is None:
                    return
                st = fake.store
                with st.lock:
                    if path not in st.dirs and path not in st.files:
                        return self._send(404, b"Nicht gefunden")
                    items = [path]
                    if path in st.dirs and self.headers.get("Depth", "1") != "0":
                        items += st.children(path)
                    parts = ['<?xml version="1.0" encoding="utf-8"?><D:multistatus xmlns:D="DAV:">']
                    for p in items:
                        if p in st.dirs:
                            href = quote(p) + "/"
                            props = "<D:resourcetype><D:collection/></D:resourcetype>"
                        else:
                            data, etag, mtime = st.files[p]
                            href = quote(p)
                            props = (f"<D:resourcetype/><D:getetag>{escape(etag)}</D:getetag>"
                                     f"<D:getcontentlength>{len(data)}</D:getcontentlength>"
                                     f"<D:getlastmodified>{formatdate(mtime, usegmt=True)}</D:getlastmodified>")
                        parts.append(f"<D:response><D:href>{escape(href)}</D:href><D:propstat><D:prop>{props}"
                                     "</D:prop><D:status>HTTP/1.1 200 OK</D:status></D:propstat></D:response>")
                    parts.append("</D:multistatus>")
                self._send(207, "".join(parts).encode(), {"Content-Type": "application/xml; charset=utf-8"})

            def do_GET(self):
                path = self._begin()
                if path is None:
                    return
                f = fake.store.files.get(path)
                if path in fake.fail_get:
                    return self._send(500, b"Serverfehler")
                if f is None:
                    return self._send(404, b"Nicht gefunden")
                if self._forbidden(path):
                    return self._send(403, b"Gesperrt")
                self._send(200, f[0], {"ETag": f[1], "Content-Type": "application/octet-stream"})

            def do_PUT(self):
                path = self._begin()
                if path is None:
                    return
                st = fake.store
                with st.lock:
                    if self._forbidden(path):
                        return self._send(403, "Dieser Pfad ist über WebDAV gesperrt".encode())
                    if path.rsplit("/", 1)[0] not in st.dirs:
                        return self._send(409, b"Ordner fehlt")
                    if not self._precondition(path):
                        return self._send(412, b"Vorbedingung nicht erfuellt")
                    existed = path in st.files
                    etag = st.put(path, self.req_body)
                self._send(204 if existed else 201, b"", {"ETag": etag} if fake.put_etag else {})

            def do_MKCOL(self):
                path = self._begin()
                if path is None:
                    return
                st = fake.store
                with st.lock:
                    if self._forbidden(path):
                        return self._send(403, b"Gesperrt")
                    if path in st.dirs or path in st.files:
                        return self._send(405, b"Gibt es schon")
                    if path.rsplit("/", 1)[0] not in st.dirs:
                        return self._send(409, b"Ordner fehlt")
                    st.dirs.add(path)
                self._send(201)

            def do_DELETE(self):
                path = self._begin()
                if path is None:
                    return
                st = fake.store
                with st.lock:
                    if self._forbidden(path):
                        return self._send(403, b"Gesperrt")
                    if path not in st.files and path not in st.dirs:
                        return self._send(404, b"Nicht gefunden")
                    if not self._precondition(path):
                        return self._send(412, b"Vorbedingung nicht erfuellt")
                    st.files.pop(path, None)
                    if path in st.dirs:
                        for p in [p for p in st.files if p.startswith(path + "/")]:
                            del st.files[p]
                        st.dirs = {d for d in st.dirs if d != path and not d.startswith(path + "/")}
                self._send(204)

        self.httpd = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        self.httpd.daemon_threads = True
        self.httpd.handle_error = lambda *a: None  # a client dropping an oversized answer is expected
        self.port = self.httpd.server_address[1]
        self.url = f"http://127.0.0.1:{self.port}"
        self.thread = threading.Thread(target=self.httpd.serve_forever, args=(0.05,), daemon=True)

    def __enter__(self) -> "FakeDav":
        self.thread.start()
        return self

    def __exit__(self, *exc) -> None:
        self.httpd.shutdown()
        self.httpd.server_close()

    def requests(self, method: str) -> List[Tuple[str, Dict[str, str]]]:
        return [(p, h) for m, p, h in self.log if m == method]

# SPDX-FileCopyrightText: 2026 ElageR contributors
# SPDX-License-Identifier: AGPL-3.0-only
"""Minimal WebDAV client (stdlib only): PROPFIND, GET, PUT, MKCOL, DELETE.

Paths handed to and returned from this module are *decoded* absolute server
paths such as ``/dav/projects/Verstärker/amp.kicad_pcb``; percent-encoding
happens only on the wire.
"""

from __future__ import annotations

import base64
import http.client
import ipaddress
import ssl
import xml.etree.ElementTree as ET
from dataclasses import dataclass
from email.utils import parsedate_to_datetime
from typing import Dict, List, Optional, Tuple
from urllib.parse import quote, unquote, urlsplit

from . import __version__

DAV_NS = "{DAV:}"

# largest PROPFIND answer and largest file accepted (the server takes up to 256 MiB)
PROPFIND_MAX = 8 * 1024 * 1024
GET_MAX = 256 * 1024 * 1024

PROPFIND_BODY = (
    b'<?xml version="1.0" encoding="utf-8"?>'
    b'<D:propfind xmlns:D="DAV:"><D:prop>'
    b"<D:resourcetype/><D:getetag/><D:getcontentlength/><D:getlastmodified/>"
    b"</D:prop></D:propfind>"
)


class DavError(Exception):
    """A request failed with an HTTP status (or a transport error, status 0)."""

    def __init__(self, status: int, message: str, path: str = ""):
        super().__init__(message)
        self.status = status
        self.message = message
        self.path = path

    def __str__(self) -> str:
        where = f" ({self.path})" if self.path else ""
        return f"{self.status}: {self.message}{where}" if self.status else f"{self.message}{where}"


class AuthError(DavError):
    """401: wrong user name or password."""


class InsecureUrlError(ValueError):
    """Plain http to a host that is not this computer."""


@dataclass
class Entry:
    """One PROPFIND result."""

    path: str  # decoded, without trailing slash (except "/")
    is_dir: bool
    etag: Optional[str] = None
    size: Optional[int] = None
    mtime: Optional[float] = None


def is_loopback(host: str) -> bool:
    host = host.strip("[]").lower()
    if host == "localhost":
        return True
    try:
        return ipaddress.ip_address(host).is_loopback
    except ValueError:
        return False


def check_server_url(url: str) -> Tuple[str, str, int, str]:
    """Validate a server URL, return (scheme, host, port, base path without trailing slash).

    Plain http is only accepted for this computer: ElageR refuses HTTP Basic
    over plain http from other hosts anyway, and the password would travel
    in clear text.
    """
    u = urlsplit(url.strip())
    if u.scheme not in ("http", "https") or not u.hostname:
        raise InsecureUrlError("Die Server-Adresse muss mit https:// beginnen, z. B. https://elager.example.org")
    if u.scheme == "http" and not is_loopback(u.hostname):
        raise InsecureUrlError(
            "Unverschlüsseltes http:// ist nur für diesen Rechner (localhost) erlaubt – bitte https:// verwenden."
        )
    port = u.port or (443 if u.scheme == "https" else 80)
    return u.scheme, u.hostname, port, u.path.rstrip("/")


def encode_path(path: str) -> str:
    """Percent-encode a decoded server path segment by segment."""
    return quote(path, safe="/")


def _parse_mtime(text: Optional[str]) -> Optional[float]:
    if not text:
        return None
    try:
        return parsedate_to_datetime(text).timestamp()
    except (TypeError, ValueError, IndexError):
        return None


def parse_multistatus(body: bytes, base_path: str = "") -> List[Entry]:
    """Parse a PROPFIND 207 body into entries (paths decoded, base path stripped)."""
    root = ET.fromstring(body)
    out: List[Entry] = []
    for resp in root.iter(DAV_NS + "response"):
        href_el = resp.find(DAV_NS + "href")
        if href_el is None or not href_el.text:
            continue
        path = unquote(urlsplit(href_el.text.strip()).path)
        if base_path and path.startswith(base_path + "/"):
            path = path[len(base_path):]
        if len(path) > 1:
            path = path.rstrip("/")
        is_dir = False
        etag = size = mtime = None
        for ps in resp.findall(DAV_NS + "propstat"):
            status = ps.findtext(DAV_NS + "status") or ""
            if " 200" not in status:
                continue
            prop = ps.find(DAV_NS + "prop")
            if prop is None:
                continue
            rt = prop.find(DAV_NS + "resourcetype")
            if rt is not None and rt.find(DAV_NS + "collection") is not None:
                is_dir = True
            et = prop.findtext(DAV_NS + "getetag")
            if et:
                etag = et.strip()
            cl = prop.findtext(DAV_NS + "getcontentlength")
            if cl and cl.strip().isdigit():
                size = int(cl.strip())
            mtime = _parse_mtime(prop.findtext(DAV_NS + "getlastmodified")) or mtime
        out.append(Entry(path=path, is_dir=is_dir, etag=etag, size=size, mtime=mtime))
    return out


def _message(body: bytes, reason: str) -> str:
    """Short human-readable error text from a response body (ElageR sends plain text)."""
    text = body.decode("utf-8", "replace").strip()
    if not text or text.startswith("<"):
        return reason
    return text.splitlines()[0][:300]


class DavClient:
    """WebDAV client for one ElageR server, one connection reused across requests."""

    def __init__(
        self,
        server_url: str,
        user: str = "",
        password: str = "",
        ca_file: str = "",
        verify_tls: bool = True,
        timeout: float = 60.0,
    ):
        self.scheme, self.host, self.port, self.base_path = check_server_url(server_url)
        self.timeout = timeout
        self._auth = None
        if user:
            token = base64.b64encode(f"{user}:{password}".encode("utf-8")).decode("ascii")
            self._auth = "Basic " + token
        self._ctx = None
        if self.scheme == "https":
            if verify_tls:
                self._ctx = ssl.create_default_context(cafile=ca_file or None)
            else:
                self._ctx = ssl._create_unverified_context()  # noqa: S323 – explicit user choice
        self._conn: Optional[http.client.HTTPConnection] = None

    # ------------------------------------------------------------ transport

    def _connect(self) -> http.client.HTTPConnection:
        if self._conn is None:
            if self.scheme == "https":
                self._conn = http.client.HTTPSConnection(self.host, self.port, timeout=self.timeout, context=self._ctx)
            else:
                self._conn = http.client.HTTPConnection(self.host, self.port, timeout=self.timeout)
        return self._conn

    def close(self) -> None:
        if self._conn is not None:
            self._conn.close()
            self._conn = None

    def url_of(self, path: str) -> str:
        """Full URL of a decoded server path (for messages and the manifest)."""
        default = 443 if self.scheme == "https" else 80
        port = "" if self.port == default else f":{self.port}"
        host = f"[{self.host}]" if ":" in self.host else self.host
        return f"{self.scheme}://{host}{port}{self.base_path}{encode_path(path)}"

    def request(
        self, method: str, path: str, body: Optional[bytes] = None, headers: Optional[Dict[str, str]] = None,
        max_body: int = PROPFIND_MAX,
    ) -> Tuple[int, Dict[str, str], bytes]:
        """Send one request, return (status, lower-case headers, body). Retries once on a dropped connection.

        A response body above max_body is refused with status 413 (the connection is dropped).
        """
        h = {"User-Agent": f"ElageR-KiCad-Plugin/{__version__}"}
        if self._auth:
            h["Authorization"] = self._auth
        if headers:
            h.update(headers)
        if body is not None:
            h["Content-Length"] = str(len(body))
        target = self.base_path + encode_path(path)
        for attempt in (0, 1):
            # only a kept-alive connection the server closed meanwhile is retried
            reused = self._conn is not None
            conn = self._connect()
            try:
                conn.request(method, target, body=body, headers=h)
                resp = conn.getresponse()
                hdrs = {k.lower(): v for k, v in resp.getheaders()}
                length = hdrs.get("content-length", "")
                if length.isdigit() and int(length) > max_body:
                    self.close()
                    raise DavError(413, f"Antwort zu groß ({int(length) // (1024 * 1024)} MiB)", path)
                data = resp.read(max_body + 1)
                if len(data) > max_body:
                    self.close()
                    raise DavError(413, f"Antwort zu groß (über {max_body // (1024 * 1024)} MiB)", path)
                if hdrs.get("connection", "").lower() == "close":
                    self.close()
                return resp.status, hdrs, data
            except ssl.SSLCertVerificationError as e:
                self.close()
                raise DavError(0, f"TLS-Zertifikat nicht vertrauenswürdig: {e.verify_message or e}", path) from e
            except (http.client.HTTPException, ConnectionError, OSError) as e:
                self.close()
                stale = isinstance(e, (http.client.RemoteDisconnected, BrokenPipeError, ConnectionResetError))
                if attempt == 1 or not (reused and stale):
                    raise DavError(0, f"Verbindung zu {self.host} fehlgeschlagen: {e}", path) from e
        raise DavError(0, "unreachable", path)  # pragma: no cover

    def _check(self, status: int, body: bytes, path: str, ok: Tuple[int, ...], reason: str = "") -> None:
        if status in ok:
            return
        msg = _message(body, reason or http.client.responses.get(status, "Fehler"))
        if status == 401:
            raise AuthError(status, "Anmeldung abgelehnt – Benutzername oder Passwort falsch", path)
        raise DavError(status, msg, path)

    # ------------------------------------------------------------ methods

    def propfind(self, path: str, depth: int = 1) -> List[Entry]:
        status, _, body = self.request(
            "PROPFIND",
            path,
            PROPFIND_BODY,
            {"Depth": str(depth), "Content-Type": "application/xml; charset=utf-8"},
            max_body=PROPFIND_MAX,
        )
        self._check(status, body, path, (207,))
        return parse_multistatus(body, self.base_path)

    def list_dir(self, path: str) -> List[Entry]:
        """Children of a collection (without the collection itself)."""
        me = path.rstrip("/") or "/"
        return [e for e in self.propfind(me.rstrip("/") + "/", 1) if e.path != me]

    def stat(self, path: str) -> Optional[Entry]:
        try:
            entries = self.propfind(path, 0)
        except DavError as e:
            if e.status == 404:
                return None
            raise
        return entries[0] if entries else None

    def get(self, path: str) -> Tuple[bytes, Optional[str]]:
        """Download a file, return (content, ETag)."""
        status, hdrs, body = self.request("GET", path, max_body=GET_MAX)
        self._check(status, body, path, (200,))
        return body, hdrs.get("etag")

    def put(
        self, path: str, data: bytes, if_match: Optional[str] = None, if_none_match: bool = False
    ) -> Tuple[int, Optional[str]]:
        """Upload a file. Raises DavError (412 on a failed precondition). Returns (status, ETag or None)."""
        headers = {"Content-Type": "application/octet-stream"}
        if if_match:
            headers["If-Match"] = if_match
        if if_none_match:
            headers["If-None-Match"] = "*"
        status, hdrs, body = self.request("PUT", path, data, headers)
        self._check(status, body, path, (200, 201, 204))
        return status, hdrs.get("etag")

    def mkcol(self, path: str) -> bool:
        """Create a collection. True if created, False if it existed already (405)."""
        status, _, body = self.request("MKCOL", path.rstrip("/") + "/")
        if status == 405:
            return False
        self._check(status, body, path, (201,))
        return True

    def delete(self, path: str, if_match: Optional[str] = None) -> None:
        headers = {"If-Match": if_match} if if_match else None
        status, _, body = self.request("DELETE", path, None, headers)
        self._check(status, body, path, (200, 204))

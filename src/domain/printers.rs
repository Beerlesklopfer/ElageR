// SPDX-FileCopyrightText: 2026 ElageR contributors
// SPDX-License-Identifier: AGPL-3.0-only

//! Brother label printers (QL and PT series): finding them, asking for their
//! status, and the connections to talk to them (USB, serial, network).
//!
//! Both series answer the same status request (`ESC i S`) with a 32-byte reply
//! that names the series, the model, the loaded medium (width, length, kind,
//! colours) and errors. That is how ElageR learns the model and the medium
//! "from the interface". Media and printers set up by the user live in the
//! tables `elager_medium` and `elager_drucker` (edited through the generic
//! endpoints, see `misc::GENERIC_TABLES`).
//!
//! Connections, written as (`anschluss`, `adresse`):
//! * `usb`: `/dev/usb/lp0` (Linux printer driver, works next to CUPS), or the
//!   USB serial number / `04f9:209d` (direct USB access, detaches the driver)
//! * `seriell`: `/dev/ttyUSB0`, `COM3`, optionally with baud rate `@9600`
//! * `netz`: `host` or `host:port` (raw port 9100). The status comes by SNMP
//!   (Brother OID `1.3.6.1.4.1.2435.3.3.9.1.6.1.0` holds the same 32 bytes);
//!   older models (QL-7xx) do not answer the status request on port 9100.

use super::invalid;
use crate::db::{Db, Row, Value};
use anyhow::{anyhow, bail, Context, Result};
use serde::Serialize;
use std::io::{Read, Write};
use std::time::{Duration, Instant};

pub const BROTHER_VID: u16 = 0x04f9;
const STATUS_LEN: usize = 32;
const TIMEOUT: Duration = Duration::from_secs(3);

// ---------------------------------------------------------------------------
// Status reply
// ---------------------------------------------------------------------------

/// The parsed 32-byte status reply.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Status {
    /// "QL" or "PT"
    pub serie: String,
    /// Model name if the code is known, else e.g. "PT (Code 0x68)"
    pub modell: String,
    pub modell_code: u8,
    /// Readable errors (empty = ready)
    pub fehler: Vec<String>,
    pub medium: MediumInfo,
    /// What the printer is doing: "bereit", "druckt", …
    pub phase: String,
    /// The raw reply as hex, for diagnosis
    pub roh: String,
}

/// The loaded medium as the printer reports it.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct MediumInfo {
    /// Width in mm (0 = nothing loaded)
    pub breite: u8,
    /// Length in mm (0 = endless)
    pub laenge: u8,
    /// Kind as stored in `elager_medium.Art`: endlos, gestanzt, tze, …
    pub art: String,
    pub art_code: u8,
    /// Tape colour (PT only), e.g. "weiß"
    pub bandfarbe: Option<String>,
    /// Print colour (PT only), e.g. "schwarz"
    pub textfarbe: Option<String>,
}

/// QL model codes from Brother's raster command reference (status byte 4).
const QL_MODELS: &[(u8, &str)] = &[
    (0x31, "QL-560"),
    (0x32, "QL-570"),
    (0x33, "QL-580N"),
    (0x35, "QL-700"),
    (0x36, "QL-710W"),
    (0x37, "QL-720NW"),
    (0x38, "QL-800"),
    (0x39, "QL-810W"),
    (0x41, "QL-820NWB"),
    (0x43, "QL-1100"),
    (0x44, "QL-1110NWB"),
    (0x45, "QL-1115NWB"),
    (0x47, "QL-600"),
    (0x51, "QL-650TD"),
];

/// Kind of medium (status byte 11).
fn media_kind(code: u8) -> &'static str {
    match code {
        0x00 => "",
        0x0a | 0x4a => "endlos",
        0x0b | 0x4b => "gestanzt",
        0x01 => "tze",
        0x03 => "tze-unlaminiert",
        0x04 => "textil",
        0x11 => "schrumpfschlauch",
        0x13 => "fle",
        0x14 => "flex-id",
        0x15 => "satin",
        0x17 => "schrumpfschlauch-3:1",
        0xff => "unbekannt",
        _ => "anderes",
    }
}

/// Tape colour (status byte 24, PT).
fn tape_colour(code: u8) -> Option<&'static str> {
    Some(match code {
        0x00 => return None,
        0x01 => "weiß",
        0x02 => "andere",
        0x03 => "transparent",
        0x04 => "rot",
        0x05 => "blau",
        0x06 => "gelb",
        0x07 => "grün",
        0x08 => "schwarz",
        0x09 => "transparent (weiße Schrift)",
        0x20 => "matt weiß",
        0x21 => "matt transparent",
        0x22 => "matt silber",
        0x23 => "satin gold",
        0x24 => "satin silber",
        0x30 => "blau (D)",
        0x31 => "rot (D)",
        0x40 => "fluoreszierend orange",
        0x41 => "fluoreszierend gelb",
        0x50 => "beerenpink",
        0x51 => "hellgrau",
        0x52 => "limettengrün",
        0x60 => "gelb (F)",
        0x61 => "pink (F)",
        0x62 => "blau (F)",
        0x70 => "weiß (Schrumpfschlauch)",
        0x90 => "weiß (Flexi)",
        0x91 => "gelb (Flexi)",
        0xf0 => "Reinigungsband",
        0xf1 => "Schablone",
        0xff => "nicht kompatibel",
        _ => "unbekannt",
    })
}

/// Print colour (status byte 25, PT).
fn text_colour(code: u8) -> Option<&'static str> {
    Some(match code {
        0x00 => return None,
        0x01 => "weiß",
        0x02 => "andere",
        0x04 => "rot",
        0x05 => "blau",
        0x08 => "schwarz",
        0x0a => "gold",
        0x62 => "blau (F)",
        0xf0 => "Reinigung",
        0xf1 => "Schablone",
        0xff => "nicht kompatibel",
        _ => "unbekannt",
    })
}

const ERRORS_1: &[(u8, &str)] = &[
    (0x01, "Kein Medium eingelegt"),
    (0x02, "Medium zu Ende"),
    (0x04, "Schneidmesser blockiert"),
    (0x08, "Akku schwach"),
    (0x10, "Drucker wird gerade benutzt"),
    (0x20, "Drucker ausgeschaltet"),
    (0x40, "Falsches Netzteil"),
    (0x80, "Lüfter defekt"),
];
const ERRORS_2: &[(u8, &str)] = &[
    (0x01, "Falsches Medium – bitte wechseln"),
    (0x02, "Erweiterungspuffer voll"),
    (0x04, "Übertragungsfehler"),
    (0x08, "Puffer voll"),
    (0x10, "Deckel offen"),
    (0x20, "Überhitzt oder abgebrochen"),
    (0x40, "Medium wird nicht eingezogen"),
    (0x80, "Systemfehler"),
];

/// Parses a status reply. Refuses anything that is not a Brother status.
pub fn parse_status(b: &[u8]) -> Result<Status> {
    if b.len() < STATUS_LEN {
        bail!("Statusantwort zu kurz ({} statt {STATUS_LEN} Bytes)", b.len());
    }
    if b[0] != 0x80 || b[1] != 0x20 || b[2] != 0x42 {
        bail!("Keine Brother-Statusantwort (Kennung {:02x} {:02x} {:02x})", b[0], b[1], b[2]);
    }
    let serie = match b[3] {
        0x34 => "QL",
        0x30 => "PT",
        s => bail!("Unbekannte Druckerserie (Code {s:#04x})"),
    };
    let code = b[4];
    let modell = match serie {
        "QL" => QL_MODELS.iter().find(|(c, _)| *c == code).map(|(_, m)| m.to_string()),
        _ => None,
    }
    .unwrap_or_else(|| format!("{serie} (Code {code:#04x})"));
    let mut fehler = Vec::new();
    for (bit, text) in ERRORS_1 {
        if b[8] & bit != 0 {
            fehler.push(text.to_string());
        }
    }
    for (bit, text) in ERRORS_2 {
        if b[9] & bit != 0 {
            fehler.push(text.to_string());
        }
    }
    let phase = match (b[18], b[19]) {
        (0x04, _) => "ausgeschaltet",
        (0x02, _) => "Fehler",
        (_, 0x01) => "druckt",
        _ => "bereit",
    };
    let pt = serie == "PT";
    Ok(Status {
        serie: serie.into(),
        modell,
        modell_code: code,
        fehler,
        medium: MediumInfo {
            breite: b[10],
            laenge: b[17],
            art: media_kind(b[11]).into(),
            art_code: b[11],
            bandfarbe: if pt { tape_colour(b[24]).map(Into::into) } else { None },
            textfarbe: if pt { text_colour(b[25]).map(Into::into) } else { None },
        },
        phase: phase.into(),
        roh: b[..STATUS_LEN].iter().map(|x| format!("{x:02x}")).collect::<Vec<_>>().join(" "),
    })
}

/// Invalidate (clears a half-sent job), initialize, request status. QL wants
/// 200 null bytes, PT 100; 200 suits both.
pub fn status_request() -> Vec<u8> {
    let mut v = vec![0u8; 200];
    v.extend_from_slice(&[0x1b, 0x40, 0x1b, 0x69, 0x53]);
    v
}

/// Series from a model name ("QL-820NWB", "Brother PT-P750W").
pub fn series_of(model: &str) -> Option<&'static str> {
    let m = model.to_uppercase();
    if m.contains("QL-") || m.contains("QL ") {
        Some("QL")
    } else if m.contains("PT-") || m.contains("PT ") || m.contains("P-TOUCH") {
        Some("PT")
    } else {
        None
    }
}

// ---------------------------------------------------------------------------
// Connections
// ---------------------------------------------------------------------------

/// An open connection to a printer.
pub enum Conn {
    /// Linux printer driver (`/dev/usb/lp0`), opened non-blocking
    File(std::fs::File),
    Usb { w: nusb::io::EndpointWrite<nusb::transfer::Bulk>, r: nusb::io::EndpointRead<nusb::transfer::Bulk> },
    Serial(Box<dyn serialport::SerialPort>),
    Tcp(std::net::TcpStream),
}

impl Conn {
    /// Opens the connection described by (`anschluss`, `adresse`).
    pub fn open(anschluss: &str, adresse: &str) -> Result<Conn> {
        let adresse = adresse.trim();
        if adresse.is_empty() {
            bail!("Adresse des Druckers fehlt");
        }
        match anschluss {
            "usb" if adresse.starts_with('/') => open_file(adresse),
            "usb" => open_usb(adresse),
            "seriell" => {
                let (port, baud) = match adresse.rsplit_once('@') {
                    Some((p, b)) => (p, b.parse::<u32>().map_err(|_| anyhow!("Baudrate „{b}“ ist keine Zahl"))?),
                    None => (adresse, 9600),
                };
                let p = serialport::new(port, baud)
                    .timeout(TIMEOUT)
                    .flow_control(serialport::FlowControl::Hardware)
                    .open()
                    .with_context(|| format!("Serielle Schnittstelle {port} lässt sich nicht öffnen"))?;
                Ok(Conn::Serial(p))
            }
            "netz" => {
                use std::net::ToSocketAddrs;
                let target = if adresse.contains(':') && !adresse.starts_with('[') && adresse.matches(':').count() == 1 {
                    adresse.to_string()
                } else if adresse.starts_with('[') && adresse.contains("]:") {
                    adresse.to_string()
                } else {
                    format!("{adresse}:9100")
                };
                let addr = target
                    .to_socket_addrs()
                    .with_context(|| format!("Adresse {target} ist ungültig"))?
                    .next()
                    .ok_or_else(|| anyhow!("Adresse {target} ist nicht auflösbar"))?;
                let s = std::net::TcpStream::connect_timeout(&addr, TIMEOUT)
                    .with_context(|| format!("Drucker unter {target} ist nicht erreichbar"))?;
                s.set_read_timeout(Some(TIMEOUT))?;
                s.set_write_timeout(Some(Duration::from_secs(30)))?;
                Ok(Conn::Tcp(s))
            }
            other => bail!("Unbekannter Anschluss „{other}“ (usb, seriell oder netz)"),
        }
    }

    pub fn send(&mut self, data: &[u8]) -> Result<()> {
        match self {
            Conn::File(f) => {
                // non-blocking: retry while the driver's buffer is full
                let deadline = Instant::now() + Duration::from_secs(30);
                let mut rest = data;
                while !rest.is_empty() {
                    match f.write(rest) {
                        Ok(n) => rest = &rest[n..],
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock && Instant::now() < deadline => {
                            std::thread::sleep(Duration::from_millis(20))
                        }
                        Err(e) => return Err(e.into()),
                    }
                }
                Ok(())
            }
            Conn::Usb { w, .. } => {
                w.write_all(data)?;
                w.flush()?;
                Ok(())
            }
            Conn::Serial(p) => Ok(p.write_all(data)?),
            Conn::Tcp(s) => Ok(s.write_all(data)?),
        }
    }

    /// Reads `n` bytes, polling until `timeout`.
    pub fn receive(&mut self, n: usize, timeout: Duration) -> Result<Vec<u8>> {
        let deadline = Instant::now() + timeout;
        let mut out = Vec::with_capacity(n);
        let mut buf = vec![0u8; n.max(64)];
        while out.len() < n {
            let want = n - out.len();
            let got = match self {
                Conn::File(f) => f.read(&mut buf[..want]),
                Conn::Usb { r, .. } => r.read(&mut buf[..want]),
                Conn::Serial(p) => p.read(&mut buf[..want]),
                Conn::Tcp(s) => s.read(&mut buf[..want]),
            };
            match got {
                Ok(0) => {}
                Ok(k) => out.extend_from_slice(&buf[..k]),
                Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {}
                Err(e) => return Err(e.into()),
            }
            if out.len() < n {
                if Instant::now() >= deadline {
                    bail!("Der Drucker hat nicht geantwortet ({} von {n} Bytes)", out.len());
                }
                std::thread::sleep(Duration::from_millis(30));
            }
        }
        Ok(out)
    }

    /// Asks for the status and parses the reply.
    pub fn status(&mut self) -> Result<Status> {
        self.send(&status_request())?;
        parse_status(&self.receive(STATUS_LEN, TIMEOUT)?)
    }
}

#[cfg(target_os = "linux")]
fn open_file(path: &str) -> Result<Conn> {
    use std::os::unix::fs::OpenOptionsExt;
    const O_NONBLOCK: i32 = 0o4000;
    let f = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(O_NONBLOCK)
        .open(path)
        .with_context(|| format!("{path} lässt sich nicht öffnen (Benutzer in der Gruppe „lp“?)"))?;
    Ok(Conn::File(f))
}

#[cfg(not(target_os = "linux"))]
fn open_file(path: &str) -> Result<Conn> {
    bail!("Gerätedatei {path} gibt es nur unter Linux")
}

/// Finds a Brother USB device by serial number or "vid:pid".
fn usb_device(adresse: &str) -> Result<nusb::DeviceInfo> {
    use nusb::MaybeFuture;
    let wanted_pid = adresse
        .split_once(':')
        .and_then(|(v, p)| (u16::from_str_radix(v, 16).ok() == Some(BROTHER_VID)).then_some(p))
        .and_then(|p| u16::from_str_radix(p, 16).ok());
    nusb::list_devices()
        .wait()
        .context("USB-Geräte lassen sich nicht auflisten")?
        .filter(|d| d.vendor_id() == BROTHER_VID)
        .find(|d| match wanted_pid {
            Some(pid) => d.product_id() == pid,
            None => d.serial_number() == Some(adresse),
        })
        .ok_or_else(|| anyhow!("Brother-USB-Gerät „{adresse}“ ist nicht angeschlossen"))
}

fn open_usb(adresse: &str) -> Result<Conn> {
    use nusb::descriptors::TransferType;
    use nusb::transfer::{Bulk, Direction, In, Out};
    use nusb::MaybeFuture;
    let info = usb_device(adresse)?;
    let dev = info
        .open()
        .wait()
        .with_context(|| format!("USB-Gerät „{adresse}“ lässt sich nicht öffnen (Rechte auf /dev/bus/usb?)"))?;
    // the printer interface (class 7) with one bulk endpoint each way
    let cfg = dev.active_configuration().map_err(|e| anyhow!("USB-Konfiguration: {e}"))?;
    let (num, out_ep, in_ep) = cfg
        .interfaces()
        .filter_map(|i| i.alt_settings().next())
        .filter(|a| a.class() == 7)
        .find_map(|a| {
            let bulk = |dir| a.endpoints().find(|e| e.transfer_type() == TransferType::Bulk && e.direction() == dir).map(|e| e.address());
            Some((a.interface_number(), bulk(Direction::Out)?, bulk(Direction::In)?))
        })
        .ok_or_else(|| anyhow!("Das USB-Gerät hat keine Drucker-Schnittstelle"))?;
    drop(cfg);
    let intf = dev.detach_and_claim_interface(num).wait().context("Drucker-Schnittstelle ist belegt")?;
    let w = intf.endpoint::<Bulk, Out>(out_ep)?.writer(16384).with_write_timeout(Duration::from_secs(30));
    let r = intf.endpoint::<Bulk, In>(in_ep)?.reader(64).with_read_timeout(Duration::from_millis(200));
    Ok(Conn::Usb { w, r })
}

/// Opens, asks for the status, closes. Blocking. Network printers are asked
/// by SNMP first, then on the raw port.
pub fn query_status(anschluss: &str, adresse: &str) -> Result<Status> {
    if anschluss == "netz" {
        let host = host_of(adresse);
        match snmp_get(&host, BROTHER_STATUS_OID) {
            Ok(b) => return parse_status(&b),
            Err(snmp) => {
                return Conn::open(anschluss, adresse)
                    .and_then(|mut c| c.status())
                    .map_err(|e| anyhow!("{e:#} (SNMP: {snmp:#})"));
            }
        }
    }
    Conn::open(anschluss, adresse)?.status()
}

/// Host part of "host", "host:port", "[v6]:port".
fn host_of(adresse: &str) -> String {
    let a = adresse.trim();
    if let Some(rest) = a.strip_prefix('[') {
        return rest.split(']').next().unwrap_or(rest).to_string();
    }
    match a.matches(':').count() {
        1 => a.split(':').next().unwrap_or(a).to_string(),
        _ => a.to_string(),
    }
}

// ---------------------------------------------------------------------------
// SNMP v1 GET (just enough for one OCTET STRING, community "public")
// ---------------------------------------------------------------------------

const BROTHER_STATUS_OID: &str = "1.3.6.1.4.1.2435.3.3.9.1.6.1.0";

fn ber(tag: u8, v: &[u8]) -> Vec<u8> {
    let mut out = vec![tag];
    let n = v.len();
    if n < 128 {
        out.push(n as u8);
    } else {
        let b: Vec<u8> = n.to_be_bytes().into_iter().skip_while(|x| *x == 0).collect();
        out.push(0x80 | b.len() as u8);
        out.extend(b);
    }
    out.extend_from_slice(v);
    out
}

fn ber_oid(oid: &str) -> Result<Vec<u8>> {
    let p: Vec<u64> = oid.split('.').map(str::parse).collect::<Result<_, _>>().map_err(|_| anyhow!("OID {oid} ungültig"))?;
    if p.len() < 2 {
        bail!("OID {oid} zu kurz");
    }
    let mut out = vec![(40 * p[0] + p[1]) as u8];
    for &x in &p[2..] {
        let mut s = vec![(x & 0x7f) as u8];
        let mut y = x >> 7;
        while y > 0 {
            s.push(0x80 | (y & 0x7f) as u8);
            y >>= 7;
        }
        out.extend(s.into_iter().rev());
    }
    Ok(ber(0x06, &out))
}

/// Reads one TLV at `i`: (tag, value, next index).
fn ber_read(b: &[u8], i: usize) -> Result<(u8, &[u8], usize)> {
    let short = || anyhow!("SNMP-Antwort unvollständig");
    let tag = *b.get(i).ok_or_else(short)?;
    let l0 = *b.get(i + 1).ok_or_else(short)? as usize;
    let (len, start) = if l0 & 0x80 == 0 {
        (l0, i + 2)
    } else {
        let n = l0 & 0x7f;
        let bytes = b.get(i + 2..i + 2 + n).ok_or_else(short)?;
        (bytes.iter().fold(0usize, |a, x| (a << 8) | *x as usize), i + 2 + n)
    };
    let v = b.get(start..start + len).ok_or_else(short)?;
    Ok((tag, v, start + len))
}

fn snmp_request(oid: &str, id: u8) -> Result<Vec<u8>> {
    let int = |x: u8| ber(0x02, &[x]);
    let varbind = ber(0x30, &ber(0x30, &[ber_oid(oid)?, vec![0x05, 0x00]].concat()));
    let pdu = ber(0xa0, &[int(id), int(0), int(0), varbind].concat());
    Ok(ber(0x30, &[int(0), ber(0x04, b"public"), pdu].concat()))
}

/// The OCTET STRING value of `oid` in an SNMP response.
fn snmp_value(d: &[u8]) -> Result<Vec<u8>> {
    let (_, msg, _) = ber_read(d, 0)?;
    let (_, _, i) = ber_read(msg, 0)?; // version
    let (_, _, i) = ber_read(msg, i)?; // community
    let (tag, pdu, _) = ber_read(msg, i)?;
    if tag != 0xa2 {
        bail!("keine SNMP-Antwort (PDU {tag:#04x})");
    }
    let (_, _, j) = ber_read(pdu, 0)?; // request id
    let (_, err, j) = ber_read(pdu, j)?;
    if err.iter().any(|x| *x != 0) {
        bail!("SNMP-Fehler {}", err.last().copied().unwrap_or(0));
    }
    let (_, _, j) = ber_read(pdu, j)?; // error index
    let (_, list, _) = ber_read(pdu, j)?;
    let (_, vb, _) = ber_read(list, 0)?;
    let (_, _, k) = ber_read(vb, 0)?; // oid
    let (tag, val, _) = ber_read(vb, k)?;
    if tag != 0x04 {
        bail!("SNMP-Wert ist kein Bytefeld (Typ {tag:#04x})");
    }
    Ok(val.to_vec())
}

/// SNMP v1 GET of one OCTET STRING (UDP 161, community "public").
fn snmp_get(host: &str, oid: &str) -> Result<Vec<u8>> {
    use std::net::{ToSocketAddrs, UdpSocket};
    let addr = (host, 161).to_socket_addrs()?.next().ok_or_else(|| anyhow!("{host} ist nicht auflösbar"))?;
    let sock = UdpSocket::bind(if addr.is_ipv4() { "0.0.0.0:0" } else { "[::]:0" })?;
    sock.set_read_timeout(Some(Duration::from_millis(1500)))?;
    let req = snmp_request(oid, 1)?;
    let mut buf = [0u8; 1500];
    for _ in 0..2 {
        sock.send_to(&req, addr)?;
        if let Ok((n, _)) = sock.recv_from(&mut buf) {
            return snmp_value(&buf[..n]);
        }
    }
    bail!("keine SNMP-Antwort von {host}")
}

// ---------------------------------------------------------------------------
// Finding printers
// ---------------------------------------------------------------------------

/// A printer (or candidate port) found on one of the interfaces.
#[derive(Debug, Clone, Serialize)]
pub struct Found {
    pub anschluss: String,
    pub adresse: String,
    /// Model as the interface names it (USB product, mDNS), if any
    pub modell: Option<String>,
    pub serie: Option<String>,
    /// Where it was found: "USB", "USB (Druckertreiber)", "seriell", "Netz (mDNS)"
    pub quelle: String,
    /// Already set up in elager_drucker (its ID)
    pub drucker_id: Option<i64>,
}

/// USB: Brother devices; those bound to the Linux printer driver are offered
/// as `/dev/usb/lpN` (works next to CUPS).
fn find_usb() -> Vec<Found> {
    use nusb::MaybeFuture;
    let Ok(list) = nusb::list_devices().wait() else { return vec![] };
    let lp = usb_printer_nodes();
    list.filter(|d| d.vendor_id() == BROTHER_VID)
        .map(|d| {
            let modell = d.product_string().map(|s| s.trim().to_string());
            let node = lp.iter().find(|(bus, addr, _)| *bus == d.bus_id() && *addr == d.device_address()).map(|(_, _, n)| n.clone());
            let (adresse, quelle) = match node {
                Some(n) => (n, "USB (Druckertreiber)"),
                None => (
                    d.serial_number().map(str::to_string).unwrap_or_else(|| format!("{BROTHER_VID:04x}:{:04x}", d.product_id())),
                    "USB",
                ),
            };
            Found {
                anschluss: "usb".into(),
                adresse,
                serie: modell.as_deref().and_then(series_of).map(Into::into),
                modell,
                quelle: quelle.into(),
                drucker_id: None,
            }
        })
        .collect()
}

/// (bus, device address, /dev/usb/lpN) of devices bound to the Linux printer driver.
#[cfg(target_os = "linux")]
fn usb_printer_nodes() -> Vec<(String, u8, String)> {
    let Ok(dir) = std::fs::read_dir("/sys/class/usbmisc") else { return vec![] };
    let read = |p: std::path::PathBuf| std::fs::read_to_string(p).ok().map(|s| s.trim().to_string());
    dir.flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            if !name.starts_with("lp") {
                return None;
            }
            // …/usbmisc/lp0/device = the interface; its parent is the device
            let dev = std::fs::canonicalize(e.path().join("device")).ok()?.parent()?.to_path_buf();
            let bus = read(dev.join("busnum"))?;
            let addr = read(dev.join("devnum"))?.parse().ok()?;
            Some((bus, addr, format!("/dev/usb/{name}")))
        })
        .collect()
}

#[cfg(not(target_os = "linux"))]
fn usb_printer_nodes() -> Vec<(String, u8, String)> {
    vec![]
}

/// Serial ports: candidates only (the model shows after a status request).
fn find_serial() -> Vec<Found> {
    serialport::available_ports()
        .unwrap_or_default()
        .into_iter()
        .map(|p| {
            let modell = match &p.port_type {
                serialport::SerialPortType::UsbPort(u) => u.product.clone(),
                _ => None,
            };
            Found {
                anschluss: "seriell".into(),
                adresse: p.port_name,
                serie: modell.as_deref().and_then(series_of).map(Into::into),
                modell,
                quelle: "seriell".into(),
                drucker_id: None,
            }
        })
        .collect()
}

/// Network: Brother printers announce their raw port by mDNS
/// (`_pdl-datastream._tcp`) with the model in the TXT record `ty`/`product`.
fn find_network(wait: Duration) -> Vec<Found> {
    use mdns_sd::{ServiceDaemon, ServiceEvent};
    let Ok(mdns) = ServiceDaemon::new() else { return vec![] };
    let Ok(rx) = mdns.browse("_pdl-datastream._tcp.local.") else { return vec![] };
    let deadline = Instant::now() + wait;
    let mut out: Vec<Found> = Vec::new();
    while let Some(left) = deadline.checked_duration_since(Instant::now()) {
        let Ok(ev) = rx.recv_timeout(left) else { break };
        let ServiceEvent::ServiceResolved(info) = ev else { continue };
        let txt = |k: &str| info.get_property_val_str(k).map(|s| s.trim_matches(|c| c == '(' || c == ')').to_string());
        let modell = txt("ty").or_else(|| txt("product"));
        let Some(m) = modell.filter(|m| m.to_lowercase().contains("brother") || series_of(m).is_some()) else { continue };
        let Some(ip) = info.get_addresses_v4().into_iter().next() else { continue };
        let adresse = if info.get_port() == 9100 { ip.to_string() } else { format!("{ip}:{}", info.get_port()) };
        if out.iter().any(|f| f.adresse == adresse) {
            continue;
        }
        let modell = m.trim_start_matches("Brother").trim().to_string();
        out.push(Found {
            anschluss: "netz".into(),
            adresse,
            serie: series_of(&modell).map(Into::into),
            modell: Some(modell),
            quelle: "Netz (mDNS)".into(),
            drucker_id: None,
        });
    }
    let _ = mdns.shutdown();
    out
}

/// Searches all interfaces (blocking, about `wait` long for the network) and
/// marks what is already set up.
pub async fn discover(db: &Db, wait: Duration) -> Result<Vec<Found>> {
    let mut found = tokio::task::spawn_blocking(move || {
        let net = std::thread::spawn(move || find_network(wait));
        let mut v = find_usb();
        v.extend(find_serial());
        v.extend(net.join().unwrap_or_default());
        v
    })
    .await?;
    let known = printers(db).await.unwrap_or_default();
    for f in &mut found {
        f.drucker_id = known
            .iter()
            .find(|r| text(r, "anschluss").as_deref() == Some(&f.anschluss) && text(r, "adresse").as_deref() == Some(&f.adresse))
            .and_then(|r| r.get("id").and_then(Value::as_i64));
    }
    Ok(found)
}

fn text(r: &Row, k: &str) -> Option<String> {
    r.get(k).and_then(Value::to_text)
}

// ---------------------------------------------------------------------------
// Tables
// ---------------------------------------------------------------------------

/// The label tables exist (extension v4 installed).
pub async fn available(db: &Db) -> bool {
    let s = db.schema().await;
    s.has_table("elager_medium") && s.has_table("elager_drucker")
}

async fn need_tables(db: &Db) -> Result<()> {
    if !available(db).await {
        return Err(invalid("Die Tabellen für den Etikettendruck fehlen (ElageR-Erweiterung v4 nicht installiert)"));
    }
    Ok(())
}

/// All label media, by series and width.
pub async fn media(db: &Db) -> Result<Vec<Row>> {
    need_tables(db).await?;
    db.query(
        "SELECT ID, Bezeichnung, Serie, Art, Material, Breite, Laenge, Druckfarben, Farbe, Klebend, Abloesbar, \
         Ausschneiden, Umriss, Variante_GUID, Info FROM elager_medium ORDER BY Serie, Breite, Laenge, Bezeichnung",
        &[],
    )
    .await
}

/// All printers set up, with the name of their medium.
pub async fn printers(db: &Db) -> Result<Vec<Row>> {
    need_tables(db).await?;
    db.query(
        "SELECT d.ID, d.Bezeichnung, d.Serie, d.Modell, d.Anschluss, d.Adresse, d.Medium_ID, m.Bezeichnung AS medium, \
         d.Verwendung, d.Aktiv, d.Info FROM elager_drucker d LEFT JOIN elager_medium m ON m.ID = d.Medium_ID \
         ORDER BY d.Bezeichnung",
        &[],
    )
    .await
}

/// Media of the table that fit what the printer reports (series, width, length).
pub fn matching_media<'a>(status: &Status, media: &'a [Row]) -> Vec<&'a Row> {
    let num = |r: &Row, k: &str| r.get(k).and_then(Value::as_f64).unwrap_or(0.0);
    media
        .iter()
        .filter(|r| text(r, "serie").as_deref() == Some(status.serie.as_str()))
        .filter(|r| status.medium.breite > 0 && (num(r, "breite") - status.medium.breite as f64).abs() < 0.6)
        .filter(|r| (num(r, "laenge") - status.medium.laenge as f64).abs() < 0.6)
        .collect()
}

/// Status of a connection plus the matching media of the table.
#[derive(Debug, Serialize)]
pub struct StatusReport {
    #[serde(flatten)]
    pub status: Status,
    /// IDs of matching rows in elager_medium
    pub medien: Vec<i64>,
}

pub async fn status(db: &Db, anschluss: &str, adresse: &str) -> Result<StatusReport> {
    let (a, b) = (anschluss.to_string(), adresse.to_string());
    let status = tokio::task::spawn_blocking(move || query_status(&a, &b))
        .await?
        .map_err(|e| invalid(format!("{e:#}")))?;
    let all = if available(db).await { media(db).await? } else { vec![] };
    let medien = matching_media(&status, &all).iter().filter_map(|r| r.get("id").and_then(Value::as_i64)).collect();
    Ok(StatusReport { status, medien })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reply(series: u8, model: u8, width: u8, kind: u8, length: u8) -> [u8; 32] {
        let mut b = [0u8; 32];
        b[..8].copy_from_slice(&[0x80, 0x20, 0x42, series, model, 0x30, 0x04, 0x00]);
        b[10] = width;
        b[11] = kind;
        b[17] = length;
        b
    }

    #[test]
    fn parses_ql_and_pt() {
        let s = parse_status(&reply(0x34, 0x41, 62, 0x0a, 0)).unwrap();
        assert_eq!((s.serie.as_str(), s.modell.as_str()), ("QL", "QL-820NWB"));
        assert_eq!((s.medium.breite, s.medium.laenge, s.medium.art.as_str()), (62, 0, "endlos"));
        assert!(s.fehler.is_empty());
        assert_eq!(s.phase, "bereit");
        assert_eq!(s.medium.bandfarbe, None);

        let mut b = reply(0x30, 0x68, 12, 0x01, 0);
        b[24] = 0x01;
        b[25] = 0x08;
        b[9] = 0x10;
        let s = parse_status(&b).unwrap();
        assert_eq!((s.serie.as_str(), s.modell.as_str()), ("PT", "PT (Code 0x68)"));
        assert_eq!(s.medium.art, "tze");
        assert_eq!(s.medium.bandfarbe.as_deref(), Some("weiß"));
        assert_eq!(s.medium.textfarbe.as_deref(), Some("schwarz"));
        assert_eq!(s.fehler, vec!["Deckel offen".to_string()]);

        let s = parse_status(&reply(0x34, 0x38, 17, 0x0b, 54)).unwrap();
        assert_eq!((s.modell.as_str(), s.medium.art.as_str(), s.medium.laenge), ("QL-800", "gestanzt", 54));
    }

    #[test]
    fn refuses_garbage() {
        assert!(parse_status(&[0x80, 0x20]).is_err());
        let mut b = reply(0x34, 0x41, 62, 0x0a, 0);
        b[2] = 0x41;
        assert!(parse_status(&b).is_err());
        b[2] = 0x42;
        b[3] = 0x99;
        assert!(parse_status(&b).is_err());
    }

    /// The label tables on each backend: created by the v4 statements (twice:
    /// idempotent), edited through the generic endpoints, listed with their
    /// medium; a medium in use cannot be deleted. SQLite always; PostgreSQL /
    /// MySQL against a disposable database in `ELAGER_TEST_LABEL_URL`.
    #[tokio::test]
    async fn label_tables_crud() {
        let dir = tempfile::tempdir().unwrap();
        let mut dbs = vec![crate::db::test_db(dir.path()).await];
        if let Ok(url) = std::env::var("ELAGER_TEST_LABEL_URL") {
            let db = Db::connect(crate::db::ConnectOptions { url, readonly: false, create: false }).await.unwrap();
            db.execute_raw("DROP TABLE IF EXISTS elager_drucker").await.unwrap();
            db.execute_raw("DROP TABLE IF EXISTS elager_medium").await.unwrap();
            dbs.push(db);
        }
        for db in dbs {
            for _ in 0..2 {
                for st in crate::db::ddl::label_statements(db.backend) {
                    db.execute_raw(&st).await.unwrap();
                }
            }
            db.reload_schema().await.unwrap();
            assert!(available(&db).await, "{}", db.backend.name());
            let actor = super::super::Actor::new("test");
            let save = |t: &'static str, id: Option<i64>, v: serde_json::Value| {
                let db = db.clone();
                let actor = actor.clone();
                async move { super::super::misc::generic_save(&db, &actor, t, id, crate::db::crud::data_from_json(&v).unwrap()).await }
            };
            let m = save("elager_medium", None, serde_json::json!({"bezeichnung": "DK-N55224", "serie": "QL", "art": "endlos", "breite": 54, "klebend": 0, "ausschneiden": 1, "umriss": 1})).await.unwrap();
            let p = save("elager_drucker", None, serde_json::json!({"bezeichnung": "QL-720NW", "serie": "QL", "modell": "QL-720NW", "anschluss": "netz", "adresse": "192.168.24.174", "medium_id": m, "aktiv": 1})).await.unwrap();
            save("elager_medium", Some(m), serde_json::json!({"farbe": "schwarz auf weiß"})).await.unwrap();
            let list = printers(&db).await.unwrap();
            assert_eq!(list.len(), 1);
            assert_eq!(list[0].get("medium").and_then(Value::to_text).as_deref(), Some("DK-N55224"));
            assert_eq!(list[0].get("id").and_then(Value::as_i64), Some(p));
            let md = media(&db).await.unwrap();
            assert_eq!(md[0].get("farbe").and_then(Value::to_text).as_deref(), Some("schwarz auf weiß"));
            assert!(md[0].get("idguid").is_none(), "maintenance fields are not listed");
            let row = crate::db::crud::get(&db, "elager_medium", m).await.unwrap().unwrap();
            assert!(row.get("idguid").and_then(Value::to_text).is_some_and(|g| g.starts_with('{')), "{}", db.backend.name());
            let e = super::super::misc::generic_delete(&db, &actor, "elager_medium", m).await.unwrap_err();
            assert!(e.to_string().contains("Drucker"), "{e}");
            super::super::misc::generic_delete(&db, &actor, "elager_drucker", p).await.unwrap();
            super::super::misc::generic_delete(&db, &actor, "elager_medium", m).await.unwrap();
        }
    }

    #[test]
    fn snmp_round_trip() {
        let req = snmp_request(BROTHER_STATUS_OID, 1).unwrap();
        // what snmp.py sends for the same OID
        assert_eq!(&req[..2], &[0x30, req.len() as u8 - 2]);
        assert!(req.windows(6).any(|w| w == b"public"));
        // a response carrying the QL-720NW reply seen on the network
        let status = [
            0x80, 0x20, 0x42, 0x34, 0x37, 0x30, 0, 0, 0, 0, 0x36, 0x0a, 0, 0, 0x1c, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        ];
        let int = |x: u8| ber(0x02, &[x]);
        let vb = ber(0x30, &ber(0x30, &[ber_oid(BROTHER_STATUS_OID).unwrap(), ber(0x04, &status)].concat()));
        let resp = ber(0x30, &[int(0), ber(0x04, b"public"), ber(0xa2, &[int(1), int(0), int(0), vb].concat())].concat());
        let s = parse_status(&snmp_value(&resp).unwrap()).unwrap();
        assert_eq!((s.modell.as_str(), s.medium.breite, s.medium.art.as_str()), ("QL-720NW", 54, "endlos"));
        assert_eq!(host_of("192.168.24.174:9100"), "192.168.24.174");
        assert_eq!(host_of("[fe80::1]:9100"), "fe80::1");
        assert_eq!(host_of("drucker"), "drucker");
    }

    #[test]
    fn series_from_names() {
        assert_eq!(series_of("QL-820NWB"), Some("QL"));
        assert_eq!(series_of("Brother PT-P750W"), Some("PT"));
        assert_eq!(series_of("HP LaserJet"), None);
    }

    #[test]
    fn status_request_ends_with_esc_i_s() {
        let r = status_request();
        assert_eq!(r.len(), 205);
        assert_eq!(&r[200..], &[0x1b, 0x40, 0x1b, 0x69, 0x53]);
    }

    #[test]
    fn matches_media_by_series_and_size() {
        use crate::db::Value as V;
        let row = |id: i64, s: &str, b: f64, l: Option<f64>| {
            let mut r = Row::new();
            r.insert("id".into(), V::Int(id));
            r.insert("serie".into(), V::Text(s.into()));
            r.insert("breite".into(), V::Float(b));
            r.insert("laenge".into(), l.map(V::Float).unwrap_or(V::Null));
            r
        };
        let media = vec![row(1, "QL", 62.0, None), row(2, "QL", 17.0, Some(54.0)), row(3, "PT", 12.0, None), row(4, "QL", 62.0, Some(29.0))];
        let s = parse_status(&reply(0x34, 0x41, 62, 0x0a, 0)).unwrap();
        let ids: Vec<i64> = matching_media(&s, &media).iter().map(|r| r.get("id").unwrap().as_i64().unwrap()).collect();
        assert_eq!(ids, vec![1]);
        let s = parse_status(&reply(0x30, 0x68, 12, 0x01, 0)).unwrap();
        let ids: Vec<i64> = matching_media(&s, &media).iter().map(|r| r.get("id").unwrap().as_i64().unwrap()).collect();
        assert_eq!(ids, vec![3]);
    }
}

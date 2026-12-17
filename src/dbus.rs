// Minimal blocking D-Bus client: just enough to read properties from system services
// (UPower) without a subprocess and without a full D-Bus library.
//
// Protocol: https://dbus.freedesktop.org/doc/dbus-specification.html
// Messages are little-endian; we send method calls and wait for their replies, skipping
// anything else the bus sends (e.g. the NameAcquired signal after Hello).

use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_millis(300);

// A property value we know how to decode
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Bool(bool),
    U32(u32),
    I32(i32),
    U64(u64),
    I64(i64),
    F64(f64),
    Str(String),
}

impl Value {
    pub fn as_f64(&self) -> Option<f64> {
        match *self {
            Value::F64(v) => Some(v),
            Value::U32(v) => Some(v as f64),
            Value::I32(v) => Some(v as f64),
            Value::U64(v) => Some(v as f64),
            Value::I64(v) => Some(v as f64),
            _ => None,
        }
    }

    pub fn as_u32(&self) -> Option<u32> {
        match *self {
            Value::U32(v) => Some(v),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match *self {
            Value::Bool(v) => Some(v),
            _ => None,
        }
    }
}

// ---- marshalling ----

struct Writer {
    buf: Vec<u8>,
}

impl Writer {
    fn align(&mut self, n: usize) {
        while !self.buf.len().is_multiple_of(n) {
            self.buf.push(0);
        }
    }
    fn u8(&mut self, v: u8) {
        self.buf.push(v);
    }
    fn u32(&mut self, v: u32) {
        self.align(4);
        self.buf.extend_from_slice(&v.to_le_bytes());
    }
    fn string(&mut self, s: &str) {
        self.u32(s.len() as u32);
        self.buf.extend_from_slice(s.as_bytes());
        self.buf.push(0);
    }
    fn signature(&mut self, s: &str) {
        self.u8(s.len() as u8);
        self.buf.extend_from_slice(s.as_bytes());
        self.buf.push(0);
    }
}

// A METHOD_CALL whose body is a list of strings
fn method_call(serial: u32, dest: &str, path: &str, iface: &str, member: &str, args: &[&str]) -> Vec<u8> {
    let mut body = Writer { buf: Vec::new() };
    for a in args {
        body.string(a);
    }

    let mut fields = Writer { buf: Vec::new() };
    let mut field = |code: u8, sig: &str, value: &str| {
        fields.align(8);
        fields.u8(code);
        fields.signature(sig);
        if sig == "g" {
            fields.signature(value);
        } else {
            fields.string(value);
        }
    };
    field(1, "o", path);
    field(2, "s", iface);
    field(3, "s", member);
    field(6, "s", dest);
    let sig = "s".repeat(args.len());
    if !sig.is_empty() {
        field(8, "g", &sig);
    }

    let mut msg = Writer { buf: Vec::with_capacity(128 + body.buf.len()) };
    msg.buf.extend_from_slice(&[b'l', 1, 0, 1]); // little endian, METHOD_CALL, no flags, version 1
    msg.u32(body.buf.len() as u32);
    msg.u32(serial);
    msg.u32(fields.buf.len() as u32);
    // The header field array starts at offset 16, which is 8-aligned, so offsets carry over
    msg.buf.extend_from_slice(&fields.buf);
    msg.align(8);
    msg.buf.extend_from_slice(&body.buf);
    msg.buf
}

struct Reader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn align(&mut self, n: usize) {
        self.pos = self.pos.next_multiple_of(n);
    }
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let s = self.buf.get(self.pos..self.pos + n)?;
        self.pos += n;
        Some(s)
    }
    fn u8(&mut self) -> Option<u8> {
        Some(self.take(1)?[0])
    }
    fn u32(&mut self) -> Option<u32> {
        self.align(4);
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }
    fn u64(&mut self) -> Option<u64> {
        self.align(8);
        Some(u64::from_le_bytes(self.take(8)?.try_into().ok()?))
    }
    fn string(&mut self) -> Option<String> {
        let len = self.u32()? as usize;
        let s = String::from_utf8(self.take(len)?.to_vec()).ok()?;
        self.take(1)?;
        Some(s)
    }
    fn signature(&mut self) -> Option<String> {
        let len = self.u8()? as usize;
        let s = String::from_utf8(self.take(len)?.to_vec()).ok()?;
        self.take(1)?;
        Some(s)
    }
    // A single complete type; None for types we don't decode
    fn value(&mut self, sig: &str) -> Option<Value> {
        Some(match sig {
            "b" => Value::Bool(self.u32()? != 0),
            "u" => Value::U32(self.u32()?),
            "i" => Value::I32(self.u32()? as i32),
            "t" => Value::U64(self.u64()?),
            "x" => Value::I64(self.u64()? as i64),
            "d" => Value::F64(f64::from_bits(self.u64()?)),
            "s" | "o" => Value::Str(self.string()?),
            "g" => Value::Str(self.signature()?),
            _ => return None,
        })
    }
}

// A received message: (type, reply serial, body signature, body)
struct Message {
    kind: u8,
    reply_serial: Option<u32>,
    signature: String,
    body: Vec<u8>,
}

fn read_message(stream: &mut impl Read) -> Option<Message> {
    let mut fixed = [0u8; 16];
    stream.read_exact(&mut fixed).ok()?;
    if fixed[0] != b'l' {
        return None; // big-endian peers don't exist on Linux in practice
    }
    let body_len = u32::from_le_bytes(fixed[4..8].try_into().ok()?) as usize;
    let fields_len = u32::from_le_bytes(fixed[12..16].try_into().ok()?) as usize;
    let header_len = (16 + fields_len).next_multiple_of(8);
    if header_len + body_len > 1 << 24 {
        return None;
    }
    let mut rest = vec![0u8; header_len - 16 + body_len];
    stream.read_exact(&mut rest).ok()?;

    let mut header = fixed.to_vec();
    header.extend_from_slice(&rest[..header_len - 16]);
    let mut r = Reader { buf: &header[..16 + fields_len], pos: 16 };
    let (mut reply_serial, mut signature) = (None, String::new());
    while r.pos < r.buf.len() {
        r.align(8);
        let code = r.u8()?;
        let sig = r.signature()?;
        let v = r.value(&sig)?;
        match (code, v) {
            (5, Value::U32(s)) => reply_serial = Some(s),
            (8, Value::Str(s)) => signature = s,
            _ => {}
        }
    }
    Some(Message { kind: fixed[1], reply_serial, signature, body: rest[header_len - 16..].to_vec() })
}

// ---- connection ----

fn system_bus_path() -> String {
    std::env::var("DBUS_SYSTEM_BUS_ADDRESS")
        .ok()
        .and_then(|a| {
            a.split(';')
                .find_map(|t| t.strip_prefix("unix:path=").map(|p| p.split(',').next().unwrap_or(p).to_string()))
        })
        .unwrap_or_else(|| "/run/dbus/system_bus_socket".into())
}

fn connect_system() -> Option<UnixStream> {
    let stream = UnixStream::connect(system_bus_path()).ok()?;
    stream.set_read_timeout(Some(TIMEOUT)).ok()?;
    stream.set_write_timeout(Some(TIMEOUT)).ok()?;
    Some(stream)
}

// SASL EXTERNAL with our uid (hex-encoded), followed by BEGIN. Sent in one go with the first
// messages, without waiting for OK, as sd-bus does: saves a round trip.
fn auth_preamble() -> Vec<u8> {
    let uid = unsafe { libc::getuid() }.to_string();
    let hex: String = uid.bytes().map(|b| format!("{b:02x}")).collect();
    format!("\0AUTH EXTERNAL {hex}\r\nBEGIN\r\n").into_bytes()
}

// Read several properties of one object in a single round trip. Missing or undecodable
// properties come back as None.
pub fn get_properties(dest: &str, path: &str, iface: &str, names: &[&str]) -> Option<Vec<Option<Value>>> {
    let stream = connect_system()?;

    // Hello must be the first call; the property calls are pipelined right behind it
    let mut out = auth_preamble();
    out.extend(method_call(1, "org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus", "Hello", &[]));
    for (i, name) in names.iter().enumerate() {
        out.extend(method_call(i as u32 + 2, dest, path, "org.freedesktop.DBus.Properties", "Get", &[iface, name]));
    }
    (&stream).write_all(&out).ok()?;

    // One buffered reader for the whole reply stream: the auth line and the messages after it
    let mut reader = BufReader::new(&stream);
    let mut line = Vec::new();
    (&mut reader).take(512).read_until(b'\n', &mut line).ok()?;
    if !line.starts_with(b"OK ") {
        return None;
    }

    let mut results = vec![None; names.len()];
    let mut pending = names.len() + 1;
    while pending > 0 {
        let msg = read_message(&mut reader)?;
        // 2 = METHOD_RETURN, 3 = ERROR
        let Some(serial) = msg.reply_serial.filter(|_| msg.kind == 2 || msg.kind == 3) else { continue };
        pending -= 1;
        let Some(idx) = (serial as usize).checked_sub(2).filter(|&i| i < names.len()) else { continue };
        if msg.kind == 2 && msg.signature == "v" {
            let mut r = Reader { buf: &msg.body, pos: 0 };
            results[idx] = r.signature().and_then(|sig| r.value(&sig));
        }
    }
    Some(results)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn method_call_roundtrip() {
        let msg = method_call(7, "org.example", "/org/example", "org.example.Iface", "Get", &["a", "bc"]);
        let parsed = read_message(&mut &msg[..]).unwrap();
        assert_eq!(parsed.kind, 1);
        assert_eq!(parsed.signature, "ss");
        let mut r = Reader { buf: &parsed.body, pos: 0 };
        assert_eq!(r.string().as_deref(), Some("a"));
        assert_eq!(r.string().as_deref(), Some("bc"));
    }

    #[test]
    fn decodes_variants() {
        let mut w = Writer { buf: Vec::new() };
        w.signature("d");
        w.align(8);
        w.buf.extend_from_slice(&86.5f64.to_bits().to_le_bytes());
        let mut r = Reader { buf: &w.buf, pos: 0 };
        let sig = r.signature().unwrap();
        assert_eq!(r.value(&sig), Some(Value::F64(86.5)));
    }

    #[test]
    fn live_bus_if_available() {
        // Works on any system with a D-Bus system bus; skipped otherwise
        if UnixStream::connect(system_bus_path()).is_err() {
            return;
        }
        let r = get_properties("org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus", &["Features"]);
        assert!(r.is_some());
    }
}

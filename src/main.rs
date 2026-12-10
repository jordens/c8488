use chrono::prelude::*;
use std::fs::File;
use std::io::prelude::*;

/// Assemble one multipart station report, keeping its wire format identifier.
#[derive(Default)]
struct Message {
    data: String,
    kind: u8,
    parts: u8,
    index: u8,
}

impl Message {
    fn push(&mut self, frame: &[u8]) -> Option<(u8, String)> {
        if frame.len() != 64 || frame[63] != 0xfd {
            self.parts = 0;
            return None;
        }
        let parts = frame[5] >> 4;
        let index = frame[5] & 15;
        if index == 1 {
            self.kind = frame[0];
            self.data.clear();
            self.index = 0;
            self.parts = parts;
        }
        if frame[0] != self.kind || index != self.index + 1 || parts != self.parts || index > parts
        {
            self.parts = 0;
            return None;
        }
        let Some(payload) = frame[7..61]
            .get(..usize::from(frame[6]))
            .and_then(|b| std::str::from_utf8(b).ok())
        else {
            self.parts = 0;
            return None;
        };
        self.data.push_str(payload);
        self.index = index;
        (index == parts).then(|| (self.kind, std::mem::take(&mut self.data)))
    }
}

fn idb(msg: &str, station: &str) -> Option<String> {
    let mut s = format!("weather,station={station} ");
    for (value, key) in msg.split(' ').zip([
        "channel",
        "_date",
        "_time",
        "indoor_temp",
        "indoor_humidity",
        "temp",     // outdoor
        "humidity", // outdoor
        "rain",     // rain mm/d
        "rate",     // rain mm/h
        "wind",     // wind mean km/h
        "gust",     // wind gusts km/h
        "dir",      // wind direction
        "wind_octant",
        "pressure",
        "pressure_local",
        "uv_index",
        "dew", // outdoor
        "outdoor_heat_index",
        "sensor1_temp",
        "sensor1_humidity",
        "sensor2_temp",
        "sensor2_humidity",
        "sensor3_temp",
        "sensor3_humidity",
        "sensor4_temp",
        "sensor4_humidity",
        "sensor5_temp",
        "sensor5_humidity",
        "sensor6_temp",
        "sensor6_humidity",
        "sensor7_temp",
        "sensor7_humidity",
    ]) {
        if key.starts_with('_') || value.chars().all(|s| "-.".contains(s)) {
            continue;
        }
        s.push_str(key);
        s.push('=');
        if key.ends_with("octant") {
            s.push('"');
        }
        s.push_str(value);
        if key.ends_with("octant") {
            s.push('"');
        }
        s.push(',');
    }
    (s.pop() == Some(',')).then_some(s)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = pico_args::Arguments::from_env();
    let verbose = args.contains("--verbose");
    let mut dev = File::options().read(true).write(true).open(
        args.opt_value_from_str("--device")?
            .unwrap_or_else(|| "/dev/hidraw0".to_string()),
    )?;

    let dt = if let Some(tz) = args.opt_value_from_str::<_, i32>("--timezone")? {
        let offset = tz
            .checked_mul(3600)
            .and_then(FixedOffset::east_opt)
            .ok_or("--timezone must be a whole number of hours from -23 to 23")?;
        Utc::now().with_timezone(&offset)
    } else {
        Local::now().into()
    };
    let mut buf = [0; 9];
    buf[1] = 0xfc;
    buf[8] = 0xfd;
    buf[2] = 0x08;
    buf[3] = (dt.year() - 2000) as _;
    buf[4] = dt.month() as _;
    buf[5] = dt.day() as _;
    dev.write_all(&buf)?;
    buf[2] = 0x09;
    buf[3] = dt.hour() as _;
    buf[4] = dt.minute() as _;
    buf[5] = dt.second() as _;
    dev.write_all(&buf)?;

    let station = args
        .opt_value_from_str("--station")?
        .unwrap_or_else(|| "c8488".to_string());
    let socket = std::net::UdpSocket::bind(
        args.opt_value_from_str("--bind")?
            .unwrap_or_else(|| "0.0.0.0:0".to_string()),
    )?;
    let target: Option<std::net::SocketAddr> = args.opt_value_from_str("--target")?;
    let every = args.opt_value_from_str("--every")?.unwrap_or(0);

    let mut buf = [0; 64];
    let mut msg = Message::default();

    let mut i = 0;
    loop {
        let len = dev.read(&mut buf)?;
        if len == 0 {
            return Err("weather station disconnected".into());
        }
        if verbose {
            eprintln!("HID {:02X?}", &buf[..len]);
        }
        let Some((kind, body)) = msg.push(&buf[..len]) else {
            continue;
        };
        if verbose {
            eprintln!("report {kind:#04x}: {body}");
        }
        if kind != 0xfe {
            continue;
        }
        if i > 0 {
            i -= 1;
            continue;
        }
        i = every;
        if let Some(line) = idb(&body, &station) {
            println!("{line}");
            if let Some(target) = target {
                socket.send_to(line.as_bytes(), target)?;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multipart_reports_keep_their_type() {
        let mut reader = Message::default();
        let mut frame = [0; 64];
        frame[6] = 1;
        frame[63] = 0xfd;
        for kind in [0xfb, 0xf1, 0xfe, 0xaa] {
            frame[0] = kind;
            frame[5] = 0x21;
            frame[7] = b'a';
            assert_eq!(reader.push(&frame), None);
            frame[0] ^= 1;
            frame[5] = 0x22;
            assert_eq!(reader.push(&frame), None);
            frame[0] = kind;
            assert_eq!(reader.push(&frame), None);
            frame[5] = 0x21;
            assert_eq!(reader.push(&frame), None);
            frame[5] = 0x22;
            frame[7] = b'b';
            assert_eq!(reader.push(&frame), Some((kind, "ab".into())));
        }
    }

    #[test]
    fn invalid_length_then_valid_report() {
        let mut frame = [0; 64];
        frame[0] = 0xfe;
        frame[5] = 0x11;
        frame[6] = 55;
        frame[63] = 0xfd;
        let mut message = Message::default();
        assert!(message.push(&frame).is_none());
        frame[6] = 1;
        frame[7] = b'1';
        let (kind, body) = message.push(&frame).unwrap();
        assert_eq!(kind, 0xfe);
        assert_eq!(
            idb(&body, "test").as_deref(),
            Some("weather,station=test channel=1")
        );
        assert!(idb("--", "test").is_none());
    }
}

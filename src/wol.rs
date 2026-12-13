use crate::config::Mac;
use std::{
    io,
    net::{Ipv4Addr, UdpSocket},
    time::Duration,
};

fn packet(mac: Mac) -> [u8; 102] {
    let mut bytes = [0xff; 102];
    for chunk in bytes[6..].chunks_exact_mut(6) {
        chunk.copy_from_slice(&mac);
    }
    bytes
}

// Linux /proc/net/route exposes IPv4 words in native byte order.
// Accept only connected LAN routes. Never take a VPN/default route for a subnet.
fn subnet(routes: &str) -> Option<Ipv4Addr> {
    fn ip(s: &str) -> Option<u32> {
        if s.len() != 8 {
            return None;
        }
        Some(u32::from_be_bytes(
            u32::from_str_radix(s, 16).ok()?.to_ne_bytes(),
        ))
    }
    for iface in ["wlan0", "eth0"] {
        let mut found = None;
        for row in routes.lines() {
            let mut fields = row.split_ascii_whitespace();
            if fields.next() != Some(iface) {
                continue;
            }
            let dst = ip(fields.next()?)?;
            let gateway = ip(fields.next()?)?;
            let flags = u16::from_str_radix(fields.next()?, 16).ok()?;
            let mask = ip(fields.nth(3)?)?;
            let bits = mask.leading_ones();
            if flags & 0x207 != 1
                || gateway != 0
                || !(1..=30).contains(&bits)
                || mask.count_ones() != bits
                || dst & !mask != 0
            {
                continue;
            }
            let addr = Ipv4Addr::from(dst | !mask);
            if addr.is_loopback() || addr.is_multicast() || addr.is_broadcast() {
                continue;
            }
            if found.is_some_and(|other| other != addr) {
                return None;
            }
            found = Some(addr);
        }
        if found.is_some() {
            return found;
        }
    }
    None
}

pub fn lan() -> Option<Ipv4Addr> {
    subnet(&std::fs::read_to_string("/proc/net/route").ok()?)
}

fn destination(local: Option<Ipv4Addr>, round: u8) -> Ipv4Addr {
    if round % 2 == 1 {
        local.unwrap_or(Ipv4Addr::BROADCAST)
    } else {
        Ipv4Addr::BROADCAST
    }
}

pub struct Sender {
    label: &'static str,
    socket: UdpSocket,
    local: Option<Ipv4Addr>,
    bytes: [u8; 102],
}

impl Sender {
    pub fn new(mac: Mac, label: &'static str) -> io::Result<Self> {
        let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))?;
        socket.set_broadcast(true)?;
        socket.set_nonblocking(true)?;
        Ok(Self {
            label,
            socket,
            local: lan(),
            bytes: packet(mac),
        })
    }
    fn send(&self, addr: Ipv4Addr, port: u16) -> io::Result<()> {
        if self.socket.send_to(&self.bytes, (addr, port))? == self.bytes.len() {
            Ok(())
        } else {
            Err(io::ErrorKind::WriteZero.into())
        }
    }
    pub fn attempt(&self, round: u8, total: u8) -> bool {
        let source = self.label;
        let preferred = destination(self.local, round);
        let label = if preferred.is_broadcast() {
            "общий"
        } else {
            "подсеть"
        };
        let result = self.send(preferred, 9);
        if result.is_ok() {
            eprintln!("{source}: UDP {round}/{total}, {label}, отправлено");
            return true;
        }
        eprintln!("{source}: UDP {round}/{total}, {label}, ошибка отправки");
        // Retry the other address only if the kernel rejected this datagram.
        if let Some(local) = self.local {
            let other = if preferred == local {
                Ipv4Addr::BROADCAST
            } else {
                local
            };
            if self.send(other, 9).is_ok() {
                eprintln!("{source}: UDP {round}/{total}, резервный адрес, отправлено");
                return true;
            }
        }
        false
    }
}

pub async fn repeat(total: u8, interval: Duration, mut send: impl FnMut(u8)) {
    for i in 2..=total {
        tokio::time::sleep(interval).await;
        send(i);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn route_selection() {
        let routes = "tun0 0000000A 00000000 0001 0 0 0 000000FF
wlan0 00000000 0101A8C0 0003 0 0 0 00000000
wlan0 0001A8C0 00000000 0001 0 0 0 00FFFFFF";
        let a = subnet(routes);
        assert_eq!(a, Some(Ipv4Addr::new(192, 168, 1, 255)));
        let b = Ipv4Addr::BROADCAST;
        assert_eq!(
            [1, 2, 3, 4].map(|i| destination(a, i)),
            [a.unwrap(), b, a.unwrap(), b]
        );
        assert_eq!(
            subnet(&routes.replace("00FFFFFF", "80FFFFFF")),
            Some(Ipv4Addr::new(192, 168, 1, 127))
        );
        for bogus in ["FFFFFFFF", "FEFFFFFF", "00FF00FF", "00000000", "bad"] {
            assert_eq!(subnet(&routes.replace("00FFFFFF", bogus)), None);
        }
        assert_eq!(subnet(&routes.replace("wlan0", "tun1")), None);
        assert_eq!(destination(None, 1), b);
        assert!(
            subnet(&format!(
                "{routes}\nwlan0 0002A8C0 00000000 0001 0 0 0 00FFFFFF"
            ))
            .is_none()
        );
    }
    #[test]
    fn loopback_broadcast() {
        // 127/8 only. No test frame goes to a physical LAN or UDP port 9.
        let mac = [2, 0, 0, 0, 0, 1];
        let tx = Sender::new(mac, "test").unwrap();
        let rx = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).unwrap();
        rx.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        tx.send(
            Ipv4Addr::new(127, 255, 255, 255),
            rx.local_addr().unwrap().port(),
        )
        .unwrap();
        let mut buf = [0; 200];
        let (size, from) = rx.recv_from(&mut buf).unwrap();
        assert!(from.ip().is_loopback());
        assert_eq!(&buf[..size], &packet(mac));
    }
    #[test]
    fn udp_loopback() {
        let mac = [2, 3, 4, 5, 6, 7];
        let tx = Sender::new(mac, "test").unwrap();
        assert!(tx.socket.broadcast().unwrap());
        let rx = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        rx.set_read_timeout(Some(Duration::from_secs(1))).unwrap();
        tx.send(Ipv4Addr::LOCALHOST, rx.local_addr().unwrap().port())
            .unwrap();
        let mut buf = [0; 200];
        let n = rx.recv(&mut buf).unwrap();
        assert_eq!(n, 102);
        assert_eq!(&buf[..6], &[255; 6]);
        assert_eq!(&buf[6..n], mac.repeat(16));
    }
}

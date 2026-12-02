use super::Device;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum PromptKey {
    Port(u32, u32),
    Device(u32),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Usb {
    pub raw: Device,
    pub name: String,
    pub product: String,
    pub serial: String,
    pub port: String,
    hash: String,
    parent_hash: String,
    pub status: &'static str,
    pub icon: &'static str,
    pub changed: String,
}

// USBGuard quotes string values and escapes quotes, backslashes and bytes as
// \xHH. Consume whole tokens: a product named `via-port "3-1"` is just a name.
fn tokens(rule: &str) -> Vec<(String, bool)> {
    let mut bytes = rule.bytes().peekable();
    let mut result = Vec::new();
    while let Some(first) = bytes.next() {
        if first.is_ascii_whitespace() {
            continue;
        }
        let quoted = first == b'"';
        let mut token = Vec::new();
        if quoted {
            while let Some(byte) = bytes.next() {
                match byte {
                    b'"' => break,
                    b'\\' => match bytes.next() {
                        Some(b'x') => {
                            let digits: Vec<_> = bytes.by_ref().take(2).collect();
                            if let Some(byte) = std::str::from_utf8(&digits)
                                .ok()
                                .and_then(|s| u8::from_str_radix(s, 16).ok())
                            {
                                token.push(byte);
                            }
                        }
                        Some(escaped) => token.push(escaped),
                        None => break,
                    },
                    _ => token.push(byte),
                }
            }
        } else {
            token.push(first);
            while bytes.peek().is_some_and(|b| !b.is_ascii_whitespace()) {
                token.push(bytes.next().unwrap());
            }
        }
        result.push((
            String::from_utf8_lossy(&token)
                .chars()
                .map(|c| if c.is_control() { ' ' } else { c })
                .collect(),
            quoted,
        ));
    }
    result
}

impl Usb {
    pub fn parse(raw: Device) -> Self {
        let fields = tokens(&raw.1);
        let value = |key: &str| {
            fields
                .windows(2)
                .find(|pair| !pair[0].1 && pair[0].0 == key)
                .map(|pair| pair[1].0.clone())
                .unwrap_or_default()
        };
        let status = match fields.first().map(|t| t.0.as_str()) {
            Some("allow") => "Allowed",
            Some("block") => "Blocked",
            Some("reject") => "Rejected",
            _ => "Unknown",
        };
        let name = value("name");
        let class = fields
            .iter()
            .position(|(t, q)| !q && t == "with-interface")
            .and_then(|i| fields[i + 1..].iter().find(|(t, _)| t != "{"))
            .map_or("", |(t, _)| t.as_str());
        Self {
            raw,
            name: if name.is_empty() {
                "Unnamed USB device".into()
            } else {
                name
            },
            product: value("id"),
            serial: value("serial"),
            port: value("via-port"),
            hash: value("hash"),
            parent_hash: value("parent-hash"),
            status,
            changed: String::new(),
            icon: match class {
                "03:01:01" => "input-keyboard-symbolic",
                "03:01:02" => "input-mouse-symbolic",
                v if v.starts_with("08:") => "drive-harddisk-usb-symbolic",
                v if v.starts_with("09:") => "network-wired-symbolic",
                v if v.starts_with("01:") => "audio-card-symbolic",
                v if v.starts_with("0e:") => "camera-web-symbolic",
                _ => "drive-removable-media-symbolic",
            },
        }
    }

    /// Linux names root hubs usbN and downstream ports N-P[.P…].
    /// Numeric components sort parents before children and port 2 before 10.
    pub fn route(&self) -> Option<Vec<u32>> {
        if let Some(bus) = self.port.strip_prefix("usb") {
            return Some(vec![bus.parse().ok()?]);
        }
        let (bus, ports) = self.port.split_once('-')?;
        let mut route = vec![bus.parse().ok()?];
        if ports != "0" {
            for port in ports.split('.') {
                route.push(port.parse().ok()?);
            }
        }
        Some(route)
    }

    pub fn prompt_key(&self) -> PromptKey {
        match self.route().as_deref() {
            Some([bus, port, ..]) => PromptKey::Port(*bus, *port),
            _ => PromptKey::Device(self.raw.0),
        }
    }

    /// Identity constraints in the per-device rules USBGuard generates.
    pub fn saved_for(&self, device: &Self) -> bool {
        !self.hash.is_empty()
            && self.hash == device.hash
            && (self.parent_hash.is_empty() || self.parent_hash == device.parent_hash)
            && (self.port.is_empty() || self.port == device.port)
            && (self.product.is_empty() || self.product == device.product)
            && (self.serial.is_empty() || self.serial == device.serial)
    }
}

/// The graphical tree remembers disconnected devices at their last port. A
/// replug may have a new USBGuard ID, while a different device may reuse a port.
pub fn remember_snapshot(history: &mut Vec<Usb>, connected: &[Usb]) {
    let now = gtk::glib::DateTime::now_local()
        .and_then(|t| t.format("%F %T"))
        .map(|t| t.to_string())
        .unwrap_or_default();
    let mut live = connected.to_vec();
    history.retain_mut(|old| {
        let present = live.iter_mut().find(|new| {
            old.raw.0 == new.raw.0
                || (!old.port.is_empty()
                    && old.port == new.port
                    && old.hash == new.hash
                    && old.product == new.product
                    && old.serial == new.serial
                    && old.name == new.name)
        });
        if let Some(new) = present {
            if old.raw == new.raw && old.status == new.status {
                new.changed.clone_from(&old.changed);
            }
            false
        } else {
            if old.status != "Removed" {
                old.changed.clone_from(&now);
            }
            old.status = "Removed";
            true
        }
    });
    // Live parents come last at a shared port, so they own new descendants.
    for mut new in live {
        if new.changed.is_empty() {
            new.changed.clone_from(&now);
        }
        history.push(new);
    }
}

pub struct Row<'a> {
    pub device: Option<&'a Usb>,
    pub parent: Option<usize>,
    pub name: String,
    pub port: String,
}

pub fn tree(devices: &[Usb]) -> Vec<Row<'_>> {
    // Sorting physical routes puts each real hub ahead of its descendants.
    // A missing ancestor still gets a grouping row, never an actionable ID.
    let mut sorted: Vec<_> = devices
        .iter()
        .map(|d| (d.route().unwrap_or_default(), d))
        .collect();
    sorted.sort_by(|a, b| a.0.cmp(&b.0));
    let mut rows = Vec::new();
    let mut paths = std::collections::BTreeMap::new();
    let mut parents_by_hash = std::collections::BTreeMap::new();
    for (route, device) in sorted {
        let mut parent = None;
        for len in 1..route.len() {
            let key = &route[..len];
            let index = paths.entry(key.to_vec()).or_insert_with(|| {
                let (port, name) = if len == 1 {
                    (format!("usb{}", key[0]), format!("USB bus {}", key[0]))
                } else {
                    let ports = key[1..]
                        .iter()
                        .map(u32::to_string)
                        .collect::<Vec<_>>()
                        .join(".");
                    (format!("{}-{ports}", key[0]), "USB hub".into())
                };
                rows.push(Row {
                    device: None,
                    parent,
                    name,
                    port,
                });
                rows.len() - 1
            });
            parent = Some(*index);
        }
        if let Some((_, parent_route)) = route.split_last() {
            if let Some(index) =
                parents_by_hash.get(&(parent_route.to_vec(), device.parent_hash.as_str()))
            {
                parent = Some(*index);
            }
        }
        if !device.hash.is_empty() {
            parents_by_hash.insert((route.clone(), device.hash.as_str()), rows.len());
        }
        paths.insert(route, rows.len());
        rows.push(Row {
            device: Some(device),
            parent,
            name: device.name.clone(),
            port: device.port.clone(),
        });
    }
    rows
}

pub fn print_tree(devices: &[Usb]) {
    println!(
        "{:<5} {:<8} {:<10} {:<12} DEVICE",
        "ID", "STATUS", "USB ID", "PORT"
    );
    let rows = tree(devices);
    let mut last = std::collections::HashMap::new();
    for (i, row) in rows.iter().enumerate() {
        last.insert(row.parent, i);
    }
    let mut prefixes = Vec::<String>::new();
    for (i, row) in rows.iter().enumerate() {
        let tail = last[&row.parent] == i;
        let prefix = row.parent.map_or("", |p| prefixes[p].as_str());
        let branch = if row.parent.is_none() {
            ""
        } else if tail {
            "└─ "
        } else {
            "├─ "
        };
        let (id, status, product) = row.device.map_or((String::new(), "", ""), |d| {
            (d.raw.0.to_string(), d.status, d.product.as_str())
        });
        println!(
            "{id:<5} {status:<8} {product:<10} {:<12} {prefix}{branch}{}",
            row.port, row.name
        );
        let extension = if row.parent.is_none() {
            ""
        } else if tail {
            "   "
        } else {
            "│  "
        };
        prefixes.push(format!("{prefix}{extension}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unplug_and_replug_at_a_reused_port() {
        let ssd = Usb::parse((42, r#"allow name "SSD" hash "a" via-port "2-1""#.into()));
        let stick = Usb::parse((43, r#"allow name "SSD" hash "b" via-port "2-1""#.into()));
        let mut history = vec![ssd.clone()];
        remember_snapshot(&mut history, &[]);
        remember_snapshot(&mut history, std::slice::from_ref(&stick));
        assert_eq!(history[0].status, "Removed");
        assert_eq!(history[1].raw, stick.raw);
        let replugged = Usb::parse((44, ssd.raw.1));
        remember_snapshot(&mut history, std::slice::from_ref(&replugged));
        assert_eq!(history.len(), 2);
        assert_eq!((history[0].raw.0, history[0].status), (43, "Removed"));
        assert_eq!(history[1].raw, replugged.raw);
    }
    #[test]
    fn prompts_group_only_devices_on_the_same_root_port() {
        let key = |id, port| Usb::parse((id, format!("block via-port \"{port}\""))).prompt_key();
        let hub = key(1, "2-1");
        assert_eq!(hub, key(2, "2-1.3"));
        assert_eq!(hub, key(3, "2-1.4.1"));
        assert_ne!(hub, key(4, "2-10"));
        assert_ne!(hub, key(5, "3-1.3"));
        assert_ne!(hub, key(6, "usb2"));
        assert_ne!(key(7, ""), key(8, ""));
    }
    #[test]
    fn out_of_order_devices_share_their_physical_hubs() {
        let devices = [(1, "2-10.4"), (2, "2-2"), (3, "usb2"), (4, "2-10.3")]
            .map(|(id, port)| Usb::parse((id, format!("allow via-port \"{port}\""))));
        let layout: Vec<_> = tree(&devices)
            .into_iter()
            .map(|r| (r.device.map(|d| d.raw.0), r.parent))
            .collect();
        // root, port 2, missing hub on port 10, then the hub's two children.
        assert_eq!(
            layout,
            [
                (Some(3), None),
                (Some(2), Some(0)),
                (None, Some(0)),
                (Some(4), Some(2)),
                (Some(1), Some(2))
            ]
        );
    }
    #[test]
    fn quoted_names_do_not_change_the_physical_route() {
        let usb = Usb::parse((
            7,
            r#"allow id 1234:5678 name "dock \"via-port\" \x26 hub" via-port "2-10.3""#.into(),
        ));
        assert_eq!(usb.name, "dock \"via-port\" & hub");
        assert_eq!(usb.route(), Some(vec![2, 10, 3]));
        assert_eq!(
            Usb::parse((8, r#"allow via-port "usb2""#.into())).route(),
            Some(vec![2])
        );
    }
}

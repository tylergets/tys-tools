use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use anyhow::Result;
use dbus::blocking::Connection;
use dbus::message::MessageType;

use crate::protocol::{CHANGED, NAME, PATH};

/// One pending wakeup covers any number of changes during a scan.
pub struct Updates {
    pub wake: SyncSender<()>,
    pending: Receiver<()>,
    online: Arc<AtomicBool>,
    fallback: Duration,
}

impl Updates {
    pub fn new(refresh_seconds: f64) -> Self {
        let (wake, pending) = mpsc::sync_channel(1);
        let online = Arc::new(AtomicBool::new(false));
        let sender = wake.clone();
        let available = online.clone();
        thread::spawn(move || loop {
            if let Err(err) = watch(&sender, &available) {
                eprintln!("typort event monitor: {err}");
            }
            if available.swap(false, Ordering::Relaxed) {
                let _ = sender.try_send(());
            }
            thread::sleep(Duration::from_secs(30));
        });
        Self {
            wake,
            pending,
            online,
            fallback: Duration::from_secs_f64(refresh_seconds),
        }
    }

    pub fn wait(&self) {
        let interval = if self.online.load(Ordering::Relaxed) {
            // Ownership, cwd and titles can change without a TCP state transition.
            Duration::from_secs(60)
        } else {
            self.fallback
        };
        let _ = self.pending.recv_timeout(interval);
    }
}

fn watch(wake: &SyncSender<()>, online: &AtomicBool) -> Result<()> {
    let conn = Connection::new_system()?;
    const BUS: &str = "org.freedesktop.DBus";
    const BUS_PATH: &str = "/org/freedesktop/DBus";
    conn.add_match_no_cb(&format!("type='signal',sender='{BUS}',path='{BUS_PATH}',interface='{BUS}',member='NameOwnerChanged',arg0='{NAME}'"))?;
    conn.add_match_no_cb(&format!(
        "type='signal',sender='{NAME}',path='{PATH}',interface='{NAME}',member='{CHANGED}'"
    ))?;
    let bus = conn.with_proxy(BUS, BUS_PATH, Duration::from_secs(5));
    let mut owner: String = match bus.method_call(BUS, "GetNameOwner", (NAME,)) {
        Ok((name,)) => name,
        Err(err) if err.name() == Some("org.freedesktop.DBus.Error.NameHasNoOwner") => {
            String::new()
        }
        Err(err) => return Err(err.into()),
    };
    online.store(!owner.is_empty(), Ordering::Relaxed);
    let _ = wake.try_send(()); // Snapshot after subscribing closes the startup race.
    loop {
        let Some(msg) = conn
            .channel()
            .blocking_pop_message(Duration::from_secs(3600))?
        else {
            continue;
        };
        if msg.msg_type() != MessageType::Signal {
            continue;
        }
        let sender = msg.sender();
        if sender.as_deref() == Some(BUS) && msg.member().as_deref() == Some("NameOwnerChanged") {
            let (name, _, next): (String, String, String) = msg.read3()?;
            if name != NAME {
                continue;
            }
            owner = next;
            online.store(!owner.is_empty(), Ordering::Relaxed);
        } else if sender.as_deref() != Some(owner.as_str())
            || msg.path().as_deref() != Some(PATH)
            || msg.interface().as_deref() != Some(NAME)
            || msg.member().as_deref() != Some(CHANGED)
        {
            continue;
        }
        let _ = wake.try_send(());
    }
}

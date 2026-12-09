use std::io::{self, Read};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use anyhow::{anyhow, ensure, Result};
use dbus::blocking::{stdintf::org_freedesktop_dbus::RequestNameReply, Connection};
use dbus::channel::Sender;
use dbus::Message;

#[path = "../protocol.rs"]
mod protocol;
use protocol::{CHANGED, NAME, PATH};

fn main() -> Result<()> {
    // The system unit installs the LISTEN filter before launching us. Never
    // consume the global trace pipe, which may belong to another tracer.
    let bus = Connection::new_system()?;
    ensure!(
        bus.request_name(NAME, false, false, true)? == RequestNameReply::PrimaryOwner,
        "D-Bus name already owned"
    );
    let (changed, pending) = mpsc::sync_channel(1);
    let reader = thread::spawn(move || -> Result<()> {
        let mut pipe = io::stdin().lock();
        let mut buffer = [0; 8192];
        loop {
            ensure!(pipe.read(&mut buffer)? != 0, "trace pipe closed");
            let _ = changed.try_send(());
        }
    });
    while pending.recv().is_ok() {
        thread::sleep(Duration::from_millis(100));
        let _ = pending.try_recv();
        let signal = Message::new_signal(PATH, NAME, CHANGED).map_err(|e| anyhow!(e))?;
        bus.send(signal).map_err(|_| anyhow!("D-Bus send failed"))?;
        bus.channel().flush();
    }
    reader.join().map_err(|_| anyhow!("trace reader stopped"))?
}

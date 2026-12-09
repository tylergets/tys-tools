use anyhow::{ensure, Context, Result};
use chrono::Utc;
use clap::Parser;
use gtk::glib::{self, ControlFlow};
use serde::Deserialize;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::time::{Duration, Instant};
use ty_common::icons::Tool;
use ty_common::tray::{self, Applet, IconState, MenuEntry, MenuIcon, TraySpec};

#[derive(Parser)]
struct Args {
    #[arg(long)]
    config: Option<PathBuf>,
    #[arg(value_parser = ["run"])]
    command: Option<String>,
}

#[derive(Deserialize)]
#[serde(default)]
struct Config {
    warn_c: f64,
    clear_c: Option<f64>,
    sensor: Option<PathBuf>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            warn_c: 98.,
            clear_c: None,
            sensor: None,
        }
    }
}

fn sensor() -> Option<PathBuf> {
    fs::read_dir("/sys/class/hwmon")
        .ok()?
        .flatten()
        .map(|d| d.path())
        .find(|p| fs::read_to_string(p.join("name")).is_ok_and(|n| n.trim() == "k10temp"))
        .map(|p| p.join("temp1_input"))
}

fn spec(temp: Option<f64>, limit: f64) -> TraySpec<()> {
    let title = temp.map_or_else(
        || "CPU sensor unavailable".into(),
        |t| format!("CPU {t:.1} °C"),
    );
    TraySpec {
        icon: if temp.is_some_and(|t| t >= limit) {
            IconState::Attention
        } else {
            IconState::Normal
        },
        menu: vec![
            MenuEntry::Label(title.clone()),
            MenuEntry::Action {
                label: "Temperature history and processes".into(),
                icon: Some(MenuIcon::Graph),
                enabled: true,
                action: (),
            },
        ],
        title,
        click_action: Some(()),
    }
}

#[derive(Default)]
struct Alert {
    since: Option<Instant>,
    last: Option<Instant>,
    id: String,
}

impl Alert {
    fn close(&mut self) {
        if !self.id.is_empty() {
            let _ = Command::new("dunstctl").args(["close", &self.id]).status();
            self.id.clear();
        }
    }

    fn update(&mut self, temp: Option<f64>, config: &Config) {
        if let Some(t) = temp.filter(|t| *t >= config.warn_c) {
            if self
                .since
                .get_or_insert_with(Instant::now)
                .elapsed()
                .as_secs()
                >= 30
                && self.last.is_none_or(|last| last.elapsed().as_secs() >= 600)
            {
                let mut cmd = Command::new("notify-send");
                if !self.id.is_empty() {
                    cmd.args(["-r", &self.id]);
                }
                let top = Command::new("ps")
                    .args(["-eo", "pid=,pcpu=,comm=", "--sort=-pcpu"])
                    .output()
                    .ok()
                    .and_then(|out| {
                        String::from_utf8_lossy(&out.stdout)
                            .lines()
                            .next()
                            .map(str::trim)
                            .map(str::to_owned)
                    })
                    .map(|row| format!("Top process (PID, CPU %, name): {row}"))
                    .unwrap_or_default();
                if let Ok(out) = cmd
                    .args([
                        "-u",
                        "critical",
                        "-a",
                        "tythermal",
                        "-p",
                        &format!("CPU hot: {t:.1} °C"),
                        &top,
                    ])
                    .output()
                {
                    if out.status.success() {
                        self.id = String::from_utf8_lossy(&out.stdout).trim().into();
                    }
                }
                self.last = Some(Instant::now());
            }
        } else {
            self.since = None;
            if temp.is_some_and(|t| t < config.clear_c.unwrap_or(config.warn_c - 8.)) {
                self.last = None;
                self.close();
            }
        }
    }
}

impl Drop for Alert {
    fn drop(&mut self) {
        self.close();
    }
}

fn record(dir: &Path, temp: f64) -> Result<()> {
    let now = Utc::now();
    let path = dir.join(format!("{}.csv", now.format("%Y-%m-%d")));
    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    writeln!(file, "{},{temp:.3}", now.timestamp())?;
    Ok(())
}

fn main() -> Result<()> {
    let cfg = ty_common::config::load::<Config>("tythermal", Args::parse().config)?.config;
    ensure!(
        cfg.warn_c.is_finite() && cfg.clear_c.is_none_or(|c| c.is_finite() && c < cfg.warn_c),
        "clear_c must be below warn_c"
    );
    let _lock = ty_common::lock::InstanceLock::acquire("tythermal")?;
    let dir = dirs::state_dir()
        .context("no state directory")?
        .join("tythermal");
    fs::create_dir_all(&dir)?;
    gtk::init()?;
    ty_common::appearance::apply_gtk();
    let (tx, rx) = tray::channel();
    let mut app = Applet::new(
        "tythermal",
        &Tool::Thermal.tray_icons(),
        spec(None, cfg.warn_c),
        tx,
    )?;
    let dashboard_dir = dir.clone();
    let mut window: Option<Child> = None;
    tray::drain_actions(rx, move |()| {
        if !window
            .as_mut()
            .is_some_and(|p| matches!(p.try_wait(), Ok(None)))
        {
            match Command::new("python3")
                .args(["-c", include_str!("dashboard.py")])
                .arg(&dashboard_dir)
                .arg(cfg.warn_c.to_string())
                .spawn()
            {
                Ok(child) => window = Some(child),
                Err(error) => eprintln!("open dashboard: {error}"),
            }
        }
        ControlFlow::Continue
    });
    let mut alerts = Alert::default();
    let mut sample = move || {
        let temp = cfg
            .sensor
            .clone()
            .or_else(sensor)
            .and_then(|p| fs::read_to_string(p).ok())
            .and_then(|s| s.trim().parse::<i32>().ok())
            .map(|v| f64::from(v) / 1000.);
        if let Some(t) = temp {
            if let Err(error) = record(&dir, t) {
                eprintln!("record temperature: {error}");
            }
        }
        app.update(spec(temp, cfg.warn_c));
        alerts.update(temp, &cfg);
        ControlFlow::Continue
    };
    let _ = sample();
    let timer = glib::timeout_add_local(Duration::from_secs(5), sample);
    glib::unix_signal_add_local_once(15, gtk::main_quit); // SIGTERM from systemd
    gtk::main();
    timer.remove();
    Ok(())
}

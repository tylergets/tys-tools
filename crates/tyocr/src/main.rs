use std::io::Write;
use std::process::{Command, ExitCode, Stdio};

use anyhow::{ensure, Context, Result};
use clap::{Parser, Subcommand};
use ty_common::{clipboard, screenshot, tray};

#[derive(Parser)]
#[command(version, about = "Select screen text and copy it to the clipboard")]
struct Cli {
    #[command(subcommand)]
    command: Option<Helper>,
}

#[derive(Subcommand)]
enum Helper {
    #[command(hide = true)]
    ServeClipboard,
}

fn main() -> Result<ExitCode> {
    if let Some(Helper::ServeClipboard) = Cli::parse().command {
        clipboard::serve_text()?;
        return Ok(ExitCode::SUCCESS);
    }
    tray::init_gtk()?;
    let Some(image) = screenshot::select_image("tyocr")? else {
        return Ok(ExitCode::SUCCESS);
    };
    let png = image.save_to_bufferv("png", &[])?;
    let mut child = Command::new("tesseract")
        .args(["stdin", "stdout", "--psm", "6", "quiet"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .context("failed to start Tesseract")?;
    let written = child
        .stdin
        .take()
        .context("missing Tesseract stdin")?
        .write_all(&png);
    let output = child.wait_with_output()?;
    ensure!(
        output.status.success(),
        "Tesseract exited with {}",
        output.status
    );
    written.context("failed to send screenshot to Tesseract")?;
    let text = std::str::from_utf8(&output.stdout)?.trim_end_matches(['\n', '\r']);
    if !text.trim().is_empty() {
        clipboard::copy_text_detached(text)?;
    }
    Ok(ExitCode::SUCCESS)
}

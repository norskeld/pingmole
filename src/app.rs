use std::fs;
use std::io::{self, Write};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Context;
use clap::Parser;
use tokio::time;

use crate::cli::{Cli, Spinner};
use crate::coord::{Coord, CurrentLocation};
use crate::filters::{self, FilterByRTT, RelaysSelection};
use crate::pinger::{RelayPingerConfig, RelaysPinger};
use crate::relays::{RelaysLoader, RelaysLoaderConfig};
use crate::reporter::Reporter;

pub async fn run() -> anyhow::Result<()> {
  let cli = Cli::parse();
  let spinner = Spinner::new();

  let (location, exit_hostname) = match cli.latitude.zip(cli.longitude) {
    | Some((latitude, longitude)) => {
      // Still try to detect the current relay, but don't fail the run because of it.
      let exit_hostname = CurrentLocation::fetch()
        .await
        .ok()
        .and_then(|current| current.exit_hostname);

      (Coord::new(latitude, longitude), exit_hostname)
    },
    | None => {
      spinner.set_message("Getting current location");

      let current = CurrentLocation::fetch().await?;

      time::sleep(Duration::from_secs(1)).await;

      (current.coord, current.exit_hostname)
    },
  };

  spinner.set_message("Loading relays");

  let loader = RelaysLoader::new(RelaysLoaderConfig {
    location,
    exit_hostname,
  });

  let relays = loader.load().await?;

  time::sleep(Duration::from_secs(1)).await;

  let selection = filters::select_by_distance(relays, cli.distance as f64);

  if selection.relays.is_empty() {
    spinner.stop();
    anyhow::bail!("Couldn't find any relays");
  }

  let fallback_note = selection
    .fallback()
    .then(|| format_fallback_note(&selection, cli.distance));

  spinner.set_message("Pinging relays");

  let config = Arc::new(
    RelayPingerConfig::new()
      .set_count(cli.count)
      .set_timeout(Duration::from_millis(cli.timeout))
      .set_interval(Duration::from_millis(cli.interval)),
  );

  let pinger = RelaysPinger::new(
    selection.relays,
    config,
    vec![Box::new(FilterByRTT::new(
      cli.rtt.map(Duration::from_millis),
    ))],
  );

  let timings = pinger.ping().await?;

  spinner.stop();

  if let Some(note) = fallback_note {
    eprintln!("{note}");
  }

  if timings.is_empty() {
    anyhow::bail!("Couldn't ping any relays");
  }

  let mut reporter = Reporter::new(timings, cli.sort_by.unwrap_or_default());
  reporter.sort();

  let output = reporter.render(cli.format)?;

  match cli.output.as_deref() {
    | Some(path) => write_file(path, &output)?,
    | None => write_stdout(&output)?,
  }

  Ok(())
}

/// Writes the rendered output to a file.
fn write_file(path: &Path, output: &str) -> anyhow::Result<()> {
  fs::write(path, output)
    .with_context(|| format!("Failed to write the output to {}", path.display()))
}

/// Writes the rendered output to stdout, treating a closed pipe as a successful exit.
fn write_stdout(output: &str) -> anyhow::Result<()> {
  match io::stdout().lock().write_all(output.as_bytes()) {
    | Ok(()) => Ok(()),
    | Err(err) if err.kind() == io::ErrorKind::BrokenPipe => Ok(()),
    | Err(err) => Err(err.into()),
  }
}

/// Renders a human-readable note about the fallback selection.
fn format_fallback_note(selection: &RelaysSelection, max_distance: usize) -> String {
  let within = match selection.within {
    | 0 => "No relays".to_owned(),
    | 1 => "Only 1 relay".to_owned(),
    | n => format!("Only {n} relays"),
  };

  let nearest = match selection.relays.len() {
    | 1 => "the nearest one".to_owned(),
    | n => format!("the {n} nearest"),
  };

  format!("{within} within {max_distance} km, using {nearest}")
}

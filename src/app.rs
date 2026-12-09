use std::sync::Arc;
use std::time::Duration;

use clap::Parser;
use tokio::time;

use crate::cli::{Cli, Spinner};
use crate::coord::{Coord, CurrentLocation};
use crate::filters::{FilterByDistance, FilterByRTT};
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

  let loader = RelaysLoader::new(
    RelaysLoaderConfig {
      location,
      exit_hostname,
    },
    vec![Box::new(FilterByDistance::new(cli.distance as f64))],
  );

  let relays = loader.load().await?;

  time::sleep(Duration::from_secs(1)).await;

  if relays.is_empty() {
    spinner.stop();
    anyhow::bail!("Couldn't find any relays");
  }

  spinner.set_message("Pinging relays");

  let config = Arc::new(
    RelayPingerConfig::new()
      .set_count(cli.count)
      .set_timeout(Duration::from_millis(cli.timeout))
      .set_interval(Duration::from_millis(cli.interval)),
  );

  let pinger = RelaysPinger::new(
    relays,
    config,
    vec![Box::new(FilterByRTT::new(
      cli.rtt.map(Duration::from_millis),
    ))],
  );

  let timings = pinger.ping().await?;

  spinner.stop();

  if timings.is_empty() {
    anyhow::bail!("Couldn't ping any relays");
  }

  let mut reporter = Reporter::new(timings, cli.sort_by.unwrap_or_default());

  reporter.sort();
  reporter.report();

  Ok(())
}

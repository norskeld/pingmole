use std::path::PathBuf;
use std::time::Duration;

use clap::builder::PossibleValue;
use clap::{Parser, ValueEnum};
use indicatif::{ProgressBar, ProgressStyle};

use crate::reporter::{Format, SortBy};

#[derive(Parser, Debug)]
#[command(version, about, long_about = None)]
pub struct Cli {
  /// Filter servers by maximum physical distance (in km). Falls back to the nearest relays if too
  /// few are found within the distance.
  #[arg(short, long, default_value_t = 500)]
  pub distance: usize,

  /// Filter servers by maximum rtt (in ms).
  #[arg(short, long)]
  pub rtt: Option<u64>,

  /// Sort by specified field.
  #[arg(short, long, value_enum)]
  pub sort_by: Option<SortBy>,

  /// Set the output format.
  #[arg(short, long, value_enum, default_value_t = Format::Table)]
  pub format: Format,

  /// Write the output to a file instead of stdout.
  #[arg(short, long, value_name = "PATH")]
  pub output: Option<PathBuf>,

  /// Set the number of pings to perform.
  #[arg(short, long, default_value_t = 8)]
  pub count: usize,

  /// Set the ping timeout (in ms).
  #[arg(long, default_value_t = 750)]
  pub timeout: u64,

  /// Set the interval between pings (in ms).
  #[arg(long, default_value_t = 1000)]
  pub interval: u64,

  /// Set the latitude.
  #[arg(long = "lat", requires = "longitude", allow_negative_numbers = true)]
  pub latitude: Option<f64>,

  /// Set the longitude.
  #[arg(long = "lon", requires = "latitude", allow_negative_numbers = true)]
  pub longitude: Option<f64>,
}

impl ValueEnum for SortBy {
  fn value_variants<'a>() -> &'a [Self] {
    &[
      Self::Country,
      Self::City,
      Self::Hostname,
      Self::MedianRTT,
      Self::MeanRTT,
      Self::Distance,
    ]
  }

  fn to_possible_value(&self) -> Option<PossibleValue> {
    Some(match self {
      | SortBy::Country => PossibleValue::new("country"),
      | SortBy::City => PossibleValue::new("city"),
      | SortBy::Hostname => PossibleValue::new("hostname"),
      | SortBy::MedianRTT => PossibleValue::new("rtt_median"),
      | SortBy::MeanRTT => PossibleValue::new("rtt_mean"),
      | SortBy::Distance => PossibleValue::new("distance"),
    })
  }
}

impl ValueEnum for Format {
  fn value_variants<'a>() -> &'a [Self] {
    &[Self::Table, Self::Json]
  }

  fn to_possible_value(&self) -> Option<PossibleValue> {
    Some(match self {
      | Format::Table => PossibleValue::new("table"),
      | Format::Json => PossibleValue::new("json"),
    })
  }
}

/// Small wrapper around the `indicatif` spinner.
pub struct Spinner {
  spinner: ProgressBar,
}

impl Spinner {
  pub fn new() -> Self {
    let style = ProgressStyle::default_spinner()
      .tick_strings(&["   ", "·  ", "·· ", "···", " ··", "  ·", "   "]);

    let spinner = ProgressBar::new_spinner();

    spinner.set_style(style);
    spinner.enable_steady_tick(Duration::from_millis(150));

    Self { spinner }
  }

  /// Sets the message of the spinner.
  pub fn set_message<S>(&self, message: S)
  where
    S: Into<String> + AsRef<str>,
  {
    self.spinner.set_message(message.into());
  }

  /// Stops the spinner and clears the message.
  pub fn stop(&self) {
    self.spinner.finish_and_clear();
  }
}

impl Default for Spinner {
  fn default() -> Self {
    Self::new()
  }
}

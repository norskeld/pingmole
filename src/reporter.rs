use std::time::Duration;

use serde::Serialize;
use tabled::builder::Builder;
use tabled::settings::object::{Columns, Rows};
use tabled::settings::{Alignment, Style};

use crate::pinger::RelayTimed;

#[derive(Clone, Debug, Default, PartialEq)]
pub enum SortBy {
  Country,
  City,
  Hostname,
  MeanRTT,
  #[default]
  MedianRTT,
  Distance,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Format {
  #[default]
  Table,
  Json,
}

#[derive(Debug)]
pub struct Reporter {
  sort_by: SortBy,
  timings: Vec<RelayTimed>,
}

/// Serializable view of a relay and its timings.
#[derive(Debug, Serialize)]
struct RelayReport<'a> {
  ip: &'a str,
  hostname: &'a str,
  country: &'a str,
  city: &'a str,
  distance_km: f64,
  rtt_median_ms: f64,
  rtt_mean_ms: f64,
}

impl Reporter {
  pub fn new(timings: Vec<RelayTimed>, sort_by: SortBy) -> Self {
    Self { sort_by, timings }
  }

  /// Sorts the relay timings.
  pub fn sort(&mut self) {
    self.timings.sort_by(|a_timed, b_timed| {
      let a_relay = a_timed.relay();
      let b_relay = b_timed.relay();

      match self.sort_by {
        | SortBy::Country => a_relay.country.cmp(&b_relay.country),
        | SortBy::City => a_relay.city.cmp(&b_relay.city),
        | SortBy::Hostname => a_relay.hostname.cmp(&b_relay.hostname),
        | SortBy::MeanRTT => a_timed.rtt_mean().cmp(&b_timed.rtt_mean()),
        | SortBy::MedianRTT => a_timed.rtt_median().cmp(&b_timed.rtt_median()),
        | SortBy::Distance => a_relay.distance.total_cmp(&b_relay.distance),
      }
    });
  }

  /// Renders the report in the given format.
  pub fn render(&self, format: Format) -> anyhow::Result<String> {
    match format {
      | Format::Table => Ok(self.render_table()),
      | Format::Json => self.render_json(),
    }
  }

  /// Builds the report table.
  fn render_table(&self) -> String {
    let mut builder = Builder::default();

    builder.push_record(self.columns(vec![
      ("#", None),
      ("IP", None),
      ("Hostname", Some(SortBy::Hostname)),
      ("Country", Some(SortBy::Country)),
      ("City", Some(SortBy::City)),
      ("Distance", Some(SortBy::Distance)),
      ("RTT median", Some(SortBy::MedianRTT)),
      ("RTT mean", Some(SortBy::MeanRTT)),
    ]));

    for (idx, timed) in self.timings.iter().enumerate() {
      let relay = timed.relay();
      let distance = relay.distance.round();
      let rtt_mean = Self::millis(timed.rtt_mean());
      let rtt_median = Self::millis(timed.rtt_median());

      builder.push_record([
        (idx + 1).to_string(),
        relay.ip.to_string(),
        relay.hostname.clone(),
        relay.country.clone(),
        relay.city.clone(),
        format!("~{distance} km"),
        format!("{rtt_median:.2} ms"),
        format!("{rtt_mean:.2} ms"),
      ]);
    }

    let mut table = builder.build();

    table
      .modify(Columns::new(5..), Alignment::right())
      .modify(Rows::new(..1), Alignment::left())
      .with(Style::rounded());

    format!("{table}\n")
  }

  /// Builds the report as JSON.
  fn render_json(&self) -> anyhow::Result<String> {
    let reports = self
      .timings
      .iter()
      .map(|timed| {
        let relay = timed.relay();

        RelayReport {
          ip: &relay.ip,
          hostname: &relay.hostname,
          country: &relay.country,
          city: &relay.city,
          distance_km: relay.distance,
          rtt_median_ms: Self::millis(timed.rtt_median()),
          rtt_mean_ms: Self::millis(timed.rtt_mean()),
        }
      })
      .collect::<Vec<_>>();

    let mut json = serde_json::to_string_pretty(&reports)?;

    json.push('\n');

    Ok(json)
  }

  /// Converts an optional duration to milliseconds rounded to two decimals.
  fn millis(duration: Option<Duration>) -> f64 {
    let millis = duration.unwrap_or_default().as_secs_f64() * 1_000.0;

    (millis * 100.0).round() / 100.0
  }

  /// Processes column names and marks the one being sorted.
  fn columns(&self, fields: Vec<(&str, Option<SortBy>)>) -> Vec<String> {
    fields
      .into_iter()
      .map(|field| {
        if let Some(sort_by) = field.1 {
          if sort_by == self.sort_by {
            format!("{} *", field.0)
          } else {
            field.0.to_string()
          }
        } else {
          field.0.to_string()
        }
      })
      .collect()
  }
}

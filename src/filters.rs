use std::fmt::Debug;
use std::time::Duration;

use crate::pinger::RelayTimed;
use crate::relays::Relay;

/// Minimum number of relays within the max distance for the fallback to be skipped.
pub const MIN_RELAYS: usize = 5;

/// Number of nearest relays the fallback selects.
pub const FALLBACK_RELAYS: usize = 10;

/// Filter trait to dynamically dispatch filters.
pub trait Filter: Debug {
  type Item;

  /// Filter predicate.
  fn matches(&self, item: &Self::Item) -> bool;
}

/// Result of selecting relays by distance.
#[derive(Debug)]
pub struct RelaysSelection {
  /// Selected relays, sorted by distance ascending.
  pub relays: Vec<Relay>,
  /// Number of relays within the max distance.
  pub within: usize,
}

impl RelaysSelection {
  /// Whether the nearest-relays fallback was applied.
  pub fn fallback(&self) -> bool {
    self.within < MIN_RELAYS
  }
}

/// Selects relays within the max distance, sorted ascending.
///
/// Falls back to the nearest relays when too few are within the max distance, so that users far
/// away from any relay still get results.
pub fn select_by_distance(mut relays: Vec<Relay>, max_distance: f64) -> RelaysSelection {
  relays.sort_by(|a, b| a.distance.total_cmp(&b.distance));

  let within = relays.partition_point(|relay| relay.distance < max_distance);

  relays.truncate(if within < MIN_RELAYS {
    FALLBACK_RELAYS
  } else {
    within
  });

  RelaysSelection { relays, within }
}

/// Filter by Round-Trip Time.
#[derive(Debug)]
pub struct FilterByRTT {
  /// RTT value to compare with. `None` means any RTT.
  rtt: Option<Duration>,
}

impl FilterByRTT {
  pub fn new(rtt: Option<Duration>) -> Self {
    Self { rtt }
  }
}

impl Filter for FilterByRTT {
  type Item = RelayTimed;

  fn matches(&self, timings: &Self::Item) -> bool {
    self.rtt.is_none_or(|filter_rtt| {
      timings
        .rtt_mean()
        .is_some_and(|relay_rtt| relay_rtt <= filter_rtt)
    })
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  fn relays(distances: &[f64]) -> Vec<Relay> {
    distances
      .iter()
      .map(|&distance| {
        Relay {
          ip: String::new(),
          hostname: String::new(),
          city: String::new(),
          country: String::new(),
          is_active: true,
          distance,
        }
      })
      .collect()
  }

  fn selected_distances(selection: &RelaysSelection) -> Vec<f64> {
    selection
      .relays
      .iter()
      .map(|relay| relay.distance)
      .collect()
  }

  #[test]
  fn keeps_all_relays_within_the_max_distance() {
    let selection = select_by_distance(relays(&[400.0, 100.0, 900.0, 200.0, 500.0, 300.0]), 550.0);

    assert!(!selection.fallback());
    assert_eq!(selection.within, 5);
    assert_eq!(
      selected_distances(&selection),
      vec![100.0, 200.0, 300.0, 400.0, 500.0]
    );
  }

  #[test]
  fn excludes_relays_at_the_exact_max_distance() {
    let selection = select_by_distance(relays(&[500.0, 450.0, 400.0, 350.0, 300.0, 250.0]), 500.0);

    assert!(!selection.fallback());
    assert_eq!(
      selected_distances(&selection),
      vec![250.0, 300.0, 350.0, 400.0, 450.0]
    );
  }

  #[test]
  fn falls_back_to_the_nearest_relays_when_too_few_are_within() {
    let selection = select_by_distance(
      relays(&[
        40.0, 300.0, 80.0, 350.0, 100.0, 400.0, 120.0, 450.0, 500.0, 550.0, 600.0, 700.0, 800.0,
        900.0, 1000.0,
      ]),
      250.0,
    );

    assert!(selection.fallback());
    assert_eq!(selection.within, 4);
    assert_eq!(
      selected_distances(&selection),
      vec![40.0, 80.0, 100.0, 120.0, 300.0, 350.0, 400.0, 450.0, 500.0, 550.0]
    );
  }

  #[test]
  fn falls_back_when_no_relays_are_within() {
    let selection = select_by_distance(
      relays(&[
        3600.0, 3500.0, 3700.0, 3800.0, 3900.0, 4000.0, 4100.0, 4200.0, 4300.0, 4400.0, 4500.0,
        4600.0,
      ]),
      500.0,
    );

    assert!(selection.fallback());
    assert_eq!(selection.within, 0);
    assert_eq!(
      selected_distances(&selection),
      vec![3500.0, 3600.0, 3700.0, 3800.0, 3900.0, 4000.0, 4100.0, 4200.0, 4300.0, 4400.0]
    );
  }

  #[test]
  fn fallback_keeps_all_relays_when_there_are_few() {
    let selection = select_by_distance(relays(&[8000.0, 100.0, 9000.0]), 500.0);

    assert!(selection.fallback());
    assert_eq!(selection.within, 1);
    assert_eq!(selected_distances(&selection), vec![100.0, 8000.0, 9000.0]);
  }
}

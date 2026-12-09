use std::env::consts;
use std::fs;
use std::path::PathBuf;

use serde_json::Value;
use thiserror::Error;

use crate::coord::Coord;
use crate::filters::Filter;

/// Macro helper to simplify accessing JSON fields and casting them.
macro_rules! get {
  ($data:expr, $field:expr, $method:ident) => {
    $data[$field]
      .$method()
      .ok_or_else(|| RelaysError::ParseFieldFailed(stringify!($field).into()))?
  };
}

/// Macro to simplify accessing values in a JSON object (map).
macro_rules! value {
  ($data:expr, $field:expr) => {
    $data
      .get($field)
      .ok_or_else(|| RelaysError::ParseFieldFailed($field.into()))?
  };
}

#[derive(Debug, Error)]
pub enum RelaysError {
  #[error("Failed to read the relay file: {path}")]
  ReadFileFailed {
    path: PathBuf,
    source: std::io::Error,
  },

  #[error("Failed to parse the relay file")]
  ParseFileFailed(serde_json::Error),

  #[error("Failed to parse the field {0}: it's either missing or malformed")]
  ParseFieldFailed(String),

  #[error("Could not load relays from the Mullvad API")]
  LoadRelaysFailed(reqwest::Error),

  #[error("Failed to parse the response")]
  ParseResponseFailed(reqwest::Error),
}

#[derive(Clone, Debug)]
pub struct Relay {
  pub ip: String,
  pub city: String,
  pub country: String,
  pub is_active: bool,
  pub distance: f64,
}

#[derive(Debug)]
pub struct RelaysLoaderConfig {
  /// Current user location.
  pub location: Coord,
  /// Hostname of the relay the user is currently connected to, if any.
  pub exit_hostname: Option<String>,
}

#[derive(Debug)]
pub struct RelaysLoader {
  /// Path to the relay file.
  path: Option<PathBuf>,
  /// Configuration/additional data needed for loading.
  config: RelaysLoaderConfig,
  /// Filters to apply to the loaded relays.
  filters: Vec<Box<dyn Filter<Item = Relay>>>,
}

impl RelaysLoader {
  pub fn new(config: RelaysLoaderConfig, filters: Vec<Box<dyn Filter<Item = Relay>>>) -> Self {
    let path = Self::resolve_path();

    Self {
      path,
      config,
      filters,
    }
  }

  /// Returns the path to the relay file.
  pub fn resolve_path() -> Option<PathBuf> {
    let path = match consts::OS {
      // NOTE: On Ubuntu and likely some other distros this is wrong.
      | "linux" => Some("/var/cache/mullvad-vpn/relays.json"),
      | "macos" => Some("/Library/Caches/mullvad-vpn/relays.json"),
      | "windows" => Some("C:/ProgramData/Mullvad VPN/cache/relays.json"),
      | _ => None,
    };

    path.map(PathBuf::from)
  }

  /// Loads the relays, either from local file or from the API.
  pub async fn load(&self) -> anyhow::Result<Vec<Relay>> {
    if matches!(&self.path, Some(path) if path.try_exists().unwrap_or(false)) {
      self.load_local()
    } else {
      self.load_remote().await
    }
  }

  /// Loads the relays from the local file.
  fn load_local(&self) -> anyhow::Result<Vec<Relay>> {
    let path = match &self.path {
      | Some(path) => path,
      | None => return Ok(Vec::new()),
    };

    let data = fs::read_to_string(path).map_err(|source| {
      RelaysError::ReadFileFailed {
        path: path.to_owned(),
        source,
      }
    })?;

    let data = serde_json::from_str::<Value>(&data).map_err(RelaysError::ParseFileFailed)?;

    self.parse_relays(&data)
  }

  /// Gets the relays using the [Mullvad API][api].
  ///
  /// [api]: https://api.mullvad.net/app/documentation/#/paths/~1v1~1relays/get
  async fn load_remote(&self) -> anyhow::Result<Vec<Relay>> {
    let response = reqwest::get("https://api.mullvad.net/app/v1/relays")
      .await
      .map_err(RelaysError::LoadRelaysFailed)?;

    let data = response
      .json::<Value>()
      .await
      .map_err(RelaysError::ParseResponseFailed)?;

    self.parse_relays(&data)
  }

  /// Parses the relays payload, shared between the local cache and the API.
  fn parse_relays(&self, data: &Value) -> anyhow::Result<Vec<Relay>> {
    let mut results = Vec::new();

    let locations = get!(data, "locations", as_object);
    let wireguard = get!(data, "wireguard", as_object);
    let relays = get!(wireguard, "relays", as_array);

    for relay in relays {
      let hostname = get!(relay, "hostname", as_str);

      // No point in pinging the relay the user is currently connected to.
      if Some(hostname) == self.config.exit_hostname.as_deref() {
        continue;
      }

      let location_code = get!(relay, "location", as_str).to_string();
      let location = value!(locations, &location_code);

      let coord = Coord::new(
        get!(location, "latitude", as_f64),
        get!(location, "longitude", as_f64),
      );

      let distance = self.config.location.distance_to(&coord);

      let relay = Relay {
        distance,
        ip: get!(relay, "ipv4_addr_in", as_str).to_string(),
        city: get!(location, "city", as_str).to_string(),
        country: get!(location, "country", as_str).to_string(),
        is_active: get!(relay, "active", as_bool),
      };

      if relay.is_active && self.filters.iter().all(|filter| filter.matches(&relay)) {
        results.push(relay);
      }
    }

    Ok(results)
  }
}

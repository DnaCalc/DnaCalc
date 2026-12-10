//! The RTD client over COM servers: calc-xll-host's one client (`calc_xll_host::rtd`), its servers
//! made from the registry and driven through IRtdServer (`rtd_native`). It never registers a COM class.
pub use calc_xll_host::{RtdClient, RtdInput};

/// An RTD client whose servers are the COM classes registered for their ProgIDs.
pub fn rtd_client() -> RtdClient {
    RtdClient::new(Box::new(crate::rtd_native::ComServers))
}

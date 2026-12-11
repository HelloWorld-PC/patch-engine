//! Fleet reporting contract.
//!
//! The open build only needs [`crate::Reporter`], which receives one app
//! outcome. A control plane needs the whole status snapshot plus enough
//! identity to attribute it to a device, without the reporter re-deriving the
//! host identity. [`FleetReporter`] is that optional extension point.

use serde::{Deserialize, Serialize};

use patch_engine_protocol::StatusReport;

use crate::Result;

/// Stable identity for the Mac that produced a report.
///
/// The struct deliberately has no user name, home directory, file path or
/// installed-app inventory. A fleet reporter sends only these fields plus the
/// [`StatusReport`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssetIdentity {
    /// `sha256:<hex>` of the hardware identifier, never the raw serial.
    pub machine_id: String,
    pub hostname: String,
    /// Human-readable OS version, such as `macOS 15.2`.
    pub os: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub serial: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
}

/// Collection metadata for one fleet report.
///
/// A report id is generated once with [`ReportContext::new`]. Reuse the same
/// context when retrying so the control plane can deduplicate the write.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportContext {
    pub report_id: String,
    /// RFC 3339 collection time, in UTC.
    pub collected_at: String,
    pub asset: AssetIdentity,
}

impl ReportContext {
    /// Build a new context with a fresh UUIDv4 report id and the current time.
    pub fn new(asset: AssetIdentity) -> Self {
        Self {
            report_id: new_report_id(),
            collected_at: jiff::Timestamp::now().to_string(),
            asset,
        }
    }

    /// Build a context with a fixed collection time.
    pub fn at(asset: AssetIdentity, collected_at: impl Into<String>) -> Self {
        Self {
            report_id: new_report_id(),
            collected_at: collected_at.into(),
            asset,
        }
    }

    /// Keep a report id across retries of the same collection.
    pub fn with_report_id(mut self, report_id: impl Into<String>) -> Self {
        self.report_id = report_id.into();
        self
    }
}

/// One complete status snapshot plus the context needed to attribute it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FleetReport {
    pub context: ReportContext,
    pub status: StatusReport,
}

impl FleetReport {
    pub fn new(context: ReportContext, status: StatusReport) -> Self {
        Self { context, status }
    }
}

/// Receives the full status report for a fleet.
pub trait FleetReporter {
    fn report_status(&self, report: &FleetReport) -> Result<()>;
}

/// Discards fleet reports.
#[derive(Debug, Default)]
pub struct NoopFleetReporter;

impl FleetReporter for NoopFleetReporter {
    fn report_status(&self, _report: &FleetReport) -> Result<()> {
        Ok(())
    }
}

/// Hash a hardware identifier for use as `machine_id`.
///
/// The raw serial or hardware UUID never leaves the Mac.
pub fn hash_machine_id(hardware_id: &str) -> String {
    format!(
        "sha256:{}",
        crate::download::sha256_hex(hardware_id.trim().as_bytes())
    )
}

fn new_report_id() -> String {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).expect("operating system randomness");
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let hex = crate::hex::encode(&bytes);
    format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn identity() -> AssetIdentity {
        AssetIdentity {
            machine_id: hash_machine_id("H52DT2XGHL"),
            hostname: "warship".into(),
            os: "macOS 15.2".into(),
            serial: Some("H52DT2XGHL".into()),
            model: Some("MacBook Pro".into()),
        }
    }

    #[test]
    fn machine_id_is_prefixed_and_stable() {
        let first = hash_machine_id(" H52DT2XGHL ");
        assert_eq!(first, hash_machine_id("H52DT2XGHL"));
        assert!(first.starts_with("sha256:"));
        assert_eq!(first.len(), "sha256:".len() + 64);
        assert!(!first.contains("H52DT2XGHL"));
    }

    #[test]
    fn report_id_is_a_uuid_v4() {
        let context = ReportContext::new(identity());
        assert_eq!(context.report_id.len(), 36);
        assert_eq!(context.report_id.as_bytes()[14], b'4');
        assert!(matches!(
            context.report_id.as_bytes()[19],
            b'8' | b'9' | b'a' | b'b'
        ));
    }

    #[test]
    fn a_retry_keeps_the_report_id() {
        let context = ReportContext::at(identity(), "2026-12-11T15:00:00Z")
            .with_report_id("00000000-0000-4000-8000-000000000000");
        assert_eq!(context.report_id, "00000000-0000-4000-8000-000000000000");
        assert_eq!(context.collected_at, "2026-12-11T15:00:00Z");
    }

    #[test]
    fn the_context_round_trips_through_json() {
        let context = ReportContext::at(identity(), "2026-12-11T15:00:00Z");
        let json = serde_json::to_value(&context).unwrap();
        assert_eq!(json["asset"]["hostname"], "warship");
        assert_eq!(json["asset"]["os"], "macOS 15.2");
        assert_eq!(
            serde_json::from_value::<ReportContext>(json).unwrap(),
            context
        );
    }

    #[test]
    fn a_noop_reporter_accepts_a_report() {
        let context = ReportContext::at(identity(), "2026-12-11T15:00:00Z");
        let report = FleetReport::new(context, StatusReport::default());
        assert!(NoopFleetReporter.report_status(&report).is_ok());
    }
}

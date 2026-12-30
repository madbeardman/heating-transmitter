//! Bounded HTTP/1.x request parsing and JSON formatting, independent of the transport.

use core::{
    fmt::{self, Write},
    net::Ipv4Addr,
};

#[cfg(test)]
#[path = "battery.rs"]
mod battery;
#[cfg(not(test))]
use crate::{battery, radio};
#[cfg(test)]
#[path = "radio.rs"]
mod radio;

pub const REQUEST_LIMIT: usize = 1024;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Route {
    Health,
    Status,
    Diagnostics,
    Thermostat,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Failure {
    BadRequest,
    NotFound,
    MethodNotAllowed,
    TooLarge,
}

impl Failure {
    pub fn status(self) -> &'static str {
        match self {
            Self::BadRequest => "400 Bad Request",
            Self::NotFound => "404 Not Found",
            Self::MethodNotAllowed => "405 Method Not Allowed",
            Self::TooLarge => "431 Request Header Fields Too Large",
        }
    }

    pub fn body(self) -> &'static str {
        match self {
            Self::BadRequest => r#"{"error":"bad_request"}"#,
            Self::NotFound => r#"{"error":"not_found"}"#,
            Self::MethodNotAllowed => r#"{"error":"method_not_allowed"}"#,
            Self::TooLarge => r#"{"error":"request_headers_too_large"}"#,
        }
    }
}

pub fn request(bytes: &[u8]) -> Option<Result<Route, Failure>> {
    if bytes.len() > REQUEST_LIMIT {
        return Some(Err(Failure::TooLarge));
    }
    if let Some(end) = bytes.windows(4).position(|part| part == b"\r\n\r\n") {
        return Some(parse_head(&bytes[..end]));
    }
    if bytes.len() == REQUEST_LIMIT {
        return Some(Err(Failure::TooLarge));
    }
    None
}

fn parse_head(bytes: &[u8]) -> Result<Route, Failure> {
    let head = core::str::from_utf8(bytes).map_err(|_| Failure::BadRequest)?;
    let mut lines = head.split("\r\n");
    let mut parts = lines.next().ok_or(Failure::BadRequest)?.split(' ');
    let method = parts
        .next()
        .filter(|value| token(value))
        .ok_or(Failure::BadRequest)?;
    let target = parts
        .next()
        .filter(|value| {
            !value.is_empty()
                && value
                    .bytes()
                    .all(|byte| byte.is_ascii_graphic() && byte != b'#')
        })
        .ok_or(Failure::BadRequest)?;
    let version = parts.next().ok_or(Failure::BadRequest)?;
    if !matches!(version, "HTTP/1.0" | "HTTP/1.1") || parts.next().is_some() {
        return Err(Failure::BadRequest);
    }

    let mut host = false;
    let mut content_length = None;
    let mut transfer_encoding = false;
    for line in lines {
        let (name, value) = line.split_once(':').ok_or(Failure::BadRequest)?;
        if !token(name)
            || !value
                .bytes()
                .all(|byte| byte == b'\t' || (b' '..=b'~').contains(&byte))
        {
            return Err(Failure::BadRequest);
        }
        let value = value.trim_ascii();
        if name.eq_ignore_ascii_case("host") {
            if host || value.is_empty() || value.contains([' ', '\t', ',']) {
                return Err(Failure::BadRequest);
            }
            host = true;
        } else if name.eq_ignore_ascii_case("content-length") {
            if content_length.is_some()
                || value.is_empty()
                || !value.bytes().all(|b| b.is_ascii_digit())
            {
                return Err(Failure::BadRequest);
            }
            content_length = Some(value.bytes().any(|b| b != b'0'));
        } else if name.eq_ignore_ascii_case("transfer-encoding") {
            if transfer_encoding || value.is_empty() {
                return Err(Failure::BadRequest);
            }
            transfer_encoding = true;
        }
    }
    if (version == "HTTP/1.1" && !host) || (transfer_encoding && content_length.is_some()) {
        return Err(Failure::BadRequest);
    }
    if method != "GET" {
        return Err(Failure::MethodNotAllowed);
    }
    if !target.starts_with('/') || transfer_encoding || content_length == Some(true) {
        return Err(Failure::BadRequest);
    }
    match target {
        "/health" => Ok(Route::Health),
        "/status" => Ok(Route::Status),
        "/thermostat" => Ok(Route::Thermostat),
        "/diagnostics" => Ok(Route::Diagnostics),
        _ => Err(Failure::NotFound),
    }
}

fn token(value: &str) -> bool {
    !value.is_empty()
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"!#$%&'*+-.^`_|~".contains(&byte))
}

pub const HEALTH: &str = r#"{"status":"ok"}"#;

// Observed groups are roughly ten minutes apart. Allow two minutes of jitter.
const FRESH_US: u64 = 720_000_000;

pub fn thermostat_json(
    out: &mut impl Write,
    latest: Option<radio::Reading>,
    live: bool,
    now_us: u64,
) -> fmt::Result {
    let Some(r) = latest else {
        return out.write_str(r#"{"availability":"unavailable","available":false,"age_seconds":null,"candidate_id":null,"heating_demand":null,"measured_temperature_c":null,"target_temperature_c":null}"#);
    };
    let age = now_us.saturating_sub(r.received_us);
    let available = live && age < FRESH_US;
    let availability = if available { "current" } else { "stale" };
    write!(
        out,
        r#"{{"availability":"{availability}","available":{available},"age_seconds":{},"candidate_id":"{:02X}{:02X}","heating_demand":"#,
        age / 1_000_000,
        r.candidate_id[0],
        r.candidate_id[1]
    )?;
    number(out, available.then_some(r.demand))?;
    write!(
        out,
        r#","measured_temperature_c":{},"target_temperature_c":{}}}"#,
        radio::Celsius(r.measured),
        radio::Celsius(r.target)
    )
}

pub fn status_json(
    out: &mut impl Write,
    uptime: u64,
    wifi: &'static str,
    battery: battery::Reading,
    rf: radio::Report,
) -> fmt::Result {
    // The caller supplies one of the firmware's fixed Wi-Fi state names.
    write!(
        out,
        "{{\"device_name\":\"{}\",\"firmware_version\":\"{}\",\"uptime_seconds\":{uptime},\"system_status\":\"ready\",\"wifi_status\":\"{wifi}\",\"rf_module_status\":\"{}\",",
        env!("CARGO_PKG_NAME"),
        env!("CARGO_PKG_VERSION"),
        rf.status()
    )?;
    out.write_str(r#""battery_level_percent":"#)?;
    number(out, battery.level)?;
    write!(
        out,
        r#","battery_status":"{}","running_on_battery":"#,
        battery.status.api()
    )?;
    number(out, battery.running_on_battery)?;
    out.write_char('}')
}

#[derive(Default)]
pub struct Diagnostics {
    pub ip: Option<Ipv4Addr>,
    pub rssi: Option<i32>,
    pub heap: Option<Heap>,
    pub reconnections: u32,
    pub backlight_on: bool,
}

pub struct Heap {
    pub total: usize,
    pub used: usize,
    pub peak: usize,
}

impl Diagnostics {
    pub fn json(&self, out: &mut impl Write, rf: radio::Report) -> fmt::Result {
        write!(
            out,
            "{{\"hardware_model\":\"M5Stack Basic Core v2.7\",\"ipv4_address\":"
        )?;
        if let Some(ip) = self.ip {
            write!(out, "\"{ip}\"")?;
        } else {
            out.write_str("null")?;
        }
        out.write_str(",\"rssi_dbm\":")?;
        number(out, self.rssi)?;
        out.write_str(",\"heap_total_bytes\":")?;
        number(out, self.heap.as_ref().map(|heap| heap.total))?;
        out.write_str(",\"heap_used_bytes\":")?;
        number(out, self.heap.as_ref().map(|heap| heap.used))?;
        out.write_str(",\"heap_free_bytes\":")?;
        number(out, self.heap.as_ref().map(|heap| heap.total - heap.used))?;
        out.write_str(",\"heap_peak_used_bytes\":")?;
        number(out, self.heap.as_ref().map(|heap| heap.peak))?;
        write!(
            out,
            ",\"wifi_reconnection_count\":{},\"display_backlight_on\":{}",
            self.reconnections, self.backlight_on
        )?;
        rf.diagnostics(out)?;
        out.write_str("}")
    }
}

fn number(out: &mut impl Write, value: Option<impl fmt::Display>) -> fmt::Result {
    match value {
        Some(value) => write!(out, "{value}"),
        None => out.write_str("null"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thermostat_availability_age_and_demand_expiry() {
        let mut json = String::new();
        thermostat_json(&mut json, None, true, 0).unwrap();
        assert_eq!(
            json,
            r#"{"availability":"unavailable","available":false,"age_seconds":null,"candidate_id":null,"heating_demand":null,"measured_temperature_c":null,"target_temperature_c":null}"#
        );
        let mut r = radio::Reading {
            received_us: 1_999_999,
            candidate_id: [0x01, 0xab],
            demand: true,
            measured: 1803,
            target: 2000,
        };
        json.clear();
        thermostat_json(&mut json, Some(r), true, r.received_us + FRESH_US - 1).unwrap();
        assert_eq!(
            json,
            r#"{"availability":"current","available":true,"age_seconds":719,"candidate_id":"01AB","heating_demand":true,"measured_temperature_c":18.03,"target_temperature_c":20.00}"#
        );
        for (live, elapsed) in [
            (false, 0),
            (true, FRESH_US),
            (true, u64::MAX - r.received_us),
        ] {
            json.clear();
            thermostat_json(&mut json, Some(r), live, r.received_us + elapsed).unwrap();
            assert!(json.starts_with(r#"{"availability":"stale","available":false,"#));
            assert!(json.contains(r#""heating_demand":null"#));
            assert!(json.len() <= 512);
        }
        r.demand = false;
        json.clear();
        thermostat_json(&mut json, Some(r), true, r.received_us).unwrap();
        assert!(json.contains(r#""heating_demand":false"#));
        assert_eq!(
            request(b"POST /thermostat HTTP/1.0\r\n\r\n"),
            Some(Err(Failure::MethodNotAllowed))
        );
    }

    #[test]
    fn runtime_status_and_last_verified_state_are_independent() {
        for (state, runtime_error, label) in [
            (None, false, "not_initialised"),
            (Some(1), false, "idle"),
            (Some(13), false, "receiving"),
            (Some(17), false, "error"),
            (Some(13), true, "error"),
        ] {
            let report = radio::Report {
                state,
                runtime_error,
                ..Default::default()
            };
            let mut json = String::new();
            status_json(
                &mut json,
                1,
                "connected",
                battery::Reading::default(),
                report,
            )
            .unwrap();
            assert!(json.contains(&format!(r#""rf_module_status":"{label}""#)));
            json.clear();
            Diagnostics::default().json(&mut json, report).unwrap();
            let value = state.map_or_else(|| "null".to_string(), |v| v.to_string());
            assert!(json.contains(&format!(r#""rf_marcstate":{value},"rf_init_error":null"#)));
        }
    }
    #[test]
    fn routes_all_get_endpoints_and_supports_split_reads() {
        assert_eq!(request(b"GET /heal"), None);
        for (path, route) in [
            ("/health", Route::Health),
            ("/status", Route::Status),
            ("/diagnostics", Route::Diagnostics),
            ("/thermostat", Route::Thermostat),
        ] {
            let req = format!("GET {path} HTTP/1.1\r\nHost: device\r\n\r\n");
            assert_eq!(request(req.as_bytes()), Some(Ok(route)));
        }
        assert_eq!(
            request(b"GET /health HTTP/1.0\r\n\r\n"),
            Some(Ok(Route::Health))
        );
    }

    #[test]
    fn classifies_missing_routes_and_unsupported_methods() {
        assert_eq!(
            request(b"GET /other HTTP/1.0\r\n\r\n"),
            Some(Err(Failure::NotFound))
        );
        assert_eq!(
            request(b"POST /health HTTP/1.0\r\nContent-Length: 1\r\n\r\nx"),
            Some(Err(Failure::MethodNotAllowed))
        );
        assert_eq!(
            request(b"OPTIONS * HTTP/1.1\r\nHost: device\r\n\r\n"),
            Some(Err(Failure::MethodNotAllowed))
        );
        assert_eq!(Failure::MethodNotAllowed.status(), "405 Method Not Allowed");
        assert_eq!(Failure::NotFound.status(), "404 Not Found");
        assert_eq!(Failure::NotFound.body(), r#"{"error":"not_found"}"#);
    }

    #[test]
    fn rejects_malformed_and_body_framed_requests() {
        for malformed in [
            "GET /health HTTP/1.1\r\n\r\n",
            "GET  /health HTTP/1.0\r\n\r\n",
            "GET /health HTTP/1.0\r\nBad header\r\n\r\n",
            "GET /health HTTP/1.1\r\nHost: device\r\nHost: device\r\n\r\n",
            "GET /health HTTP/1.0\r\nTransfer-Encoding: chunked\r\n\r\n",
            "GET /health HTTP/1.0\r\nContent-Length: 1\r\n\r\n",
            "GET /health HTTP/1.0\r\nContent-Length: 0\r\nContent-Length: 0\r\n\r\n",
        ] {
            assert_eq!(
                request(malformed.as_bytes()),
                Some(Err(Failure::BadRequest))
            );
        }
    }

    #[test]
    fn enforces_header_limit_including_terminator() {
        let mut req = b"GET /health HTTP/1.0\r\nX-Test: ".to_vec();
        req.resize(REQUEST_LIMIT - 4, b'a');
        req.extend_from_slice(b"\r\n\r\n");
        assert_eq!(request(&req), Some(Ok(Route::Health)));
        req.insert(REQUEST_LIMIT - 4, b'a');
        assert_eq!(request(&req), Some(Err(Failure::TooLarge)));
        assert_eq!(request(&req[..REQUEST_LIMIT]), Some(Err(Failure::TooLarge)));
    }

    #[test]
    fn serializes_health_and_status() {
        assert_eq!(HEALTH, r#"{"status":"ok"}"#);
        let mut json = String::new();
        status_json(
            &mut json,
            42,
            "reconnecting",
            battery::Reading::default(),
            radio::Report::default(),
        )
        .unwrap();
        assert_eq!(
            json,
            concat!(
                r#"{"device_name":""#,
                env!("CARGO_PKG_NAME"),
                r#"","firmware_version":""#,
                env!("CARGO_PKG_VERSION"),
                r#"","uptime_seconds":42,"system_status":"ready","wifi_status":"reconnecting","rf_module_status":"not_initialised","battery_level_percent":null,"battery_status":"unknown","running_on_battery":null}"#
            )
        );
    }

    #[test]
    fn battery_fields_are_typed_and_fit_the_response_buffer() {
        use battery::Status;
        for (status, level, source, suffix) in [
            (
                Status::FullyCharged,
                Some(100),
                Some(false),
                r#""battery_level_percent":100,"battery_status":"fully_charged","running_on_battery":false}"#,
            ),
            (
                Status::Charging,
                Some(75),
                Some(false),
                r#""battery_level_percent":75,"battery_status":"charging","running_on_battery":false}"#,
            ),
            (
                Status::Discharging,
                Some(50),
                Some(true),
                r#""battery_level_percent":50,"battery_status":"discharging","running_on_battery":true}"#,
            ),
            (
                Status::Unknown,
                None,
                None,
                r#""battery_level_percent":null,"battery_status":"unknown","running_on_battery":null}"#,
            ),
        ] {
            let mut out = String::new();
            status_json(
                &mut out,
                u64::MAX,
                "not_configured",
                battery::Reading {
                    level,
                    status,
                    running_on_battery: source,
                },
                radio::Report::default(),
            )
            .unwrap();
            assert!(out.ends_with(suffix));
            assert!(out.len() <= 512);
        }
    }

    #[test]
    fn serializes_present_and_unavailable_diagnostics() {
        let mut json = String::new();
        Diagnostics::default()
            .json(&mut json, radio::Report::default())
            .unwrap();
        assert_eq!(
            json,
            r#"{"hardware_model":"M5Stack Basic Core v2.7","ipv4_address":null,"rssi_dbm":null,"heap_total_bytes":null,"heap_used_bytes":null,"heap_free_bytes":null,"heap_peak_used_bytes":null,"wifi_reconnection_count":0,"display_backlight_on":false,"rf_partnum":null,"rf_version":null,"rf_marcstate":null,"rf_init_error":null}"#
        );
        json.clear();
        Diagnostics {
            ip: Some(Ipv4Addr::new(192, 0, 2, 1)),
            rssi: Some(-51),
            heap: Some(Heap {
                total: 1000,
                used: 250,
                peak: 400,
            }),
            reconnections: 2,
            backlight_on: true,
        }
        .json(&mut json, radio::Report::default())
        .unwrap();
        assert_eq!(
            json,
            r#"{"hardware_model":"M5Stack Basic Core v2.7","ipv4_address":"192.0.2.1","rssi_dbm":-51,"heap_total_bytes":1000,"heap_used_bytes":250,"heap_free_bytes":750,"heap_peak_used_bytes":400,"wifi_reconnection_count":2,"display_backlight_on":true,"rf_partnum":null,"rf_version":null,"rf_marcstate":null,"rf_init_error":null}"#
        );
    }

    #[test]
    fn radio_telemetry_is_cached_and_independent_of_system_readiness() {
        for (error, status) in [(None, "idle"), (Some(radio::Fault::Timeout), "error")] {
            let rf = radio::Report {
                part: Some(0),
                version: Some(20),
                state: Some(1),
                error,
                ..Default::default()
            };
            let mut out = String::new();
            status_json(
                &mut out,
                u64::MAX,
                "connected",
                battery::Reading::default(),
                rf,
            )
            .unwrap();
            assert!(out.contains(r#""system_status":"ready""#));
            assert!(out.contains(&format!(r#""rf_module_status":"{status}""#)));
            out.clear();
            Diagnostics::default().json(&mut out, rf).unwrap();
            assert!(out.contains(r#""rf_partnum":0,"rf_version":20,"rf_marcstate":1"#));
            assert!(out.ends_with(if error.is_some() {
                r#""rf_init_error":"ready_timeout"}"#
            } else {
                r#""rf_init_error":null}"#
            }));
            assert!(out.len() <= 512);
            let mut summary = String::new();
            rf.hardware_line(&mut summary).unwrap();
            assert!(summary.len() <= 30);
        }
    }
}

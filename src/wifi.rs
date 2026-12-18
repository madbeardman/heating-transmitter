//! Station association, DHCP and a small read-only status snapshot for the UI.

use core::{cell::Cell, net::Ipv4Addr};

use critical_section::Mutex;
use embassy_executor::Spawner;
use embassy_net::{Runner, Stack, StackResources};
use embassy_time::{Duration, Timer, with_timeout};
use esp_hal::{peripherals::WIFI, rng::Rng};
use esp_println::println;
use esp_radio::wifi::{
    AuthenticationMethodConfig, Config, ControllerConfig, Interface, WifiController,
    sta::StationConfig,
};
use static_cell::StaticCell;

use crate::wifi_retry::{Reconnections, Retry};

include!(concat!(env!("OUT_DIR"), "/wifi_credentials.rs"));

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Status {
    NotConfigured,
    Connecting,
    Connected,
    Disconnected,
    Reconnecting,
}

impl Status {
    pub fn label(self) -> &'static str {
        match self {
            Self::NotConfigured => "Not configured",
            Self::Connecting => "Connecting",
            Self::Connected => "Connected",
            Self::Disconnected => "Disconnected",
            Self::Reconnecting => "Reconnecting",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Snapshot {
    pub status: Status,
    pub ip: Option<Ipv4Addr>,
    pub rssi: Option<i32>,
    pub reconnections: u32,
}

static STATUS: Mutex<Cell<Snapshot>> = Mutex::new(Cell::new(Snapshot {
    status: Status::NotConfigured,
    ip: None,
    rssi: None,
    reconnections: 0,
}));

pub fn snapshot() -> Snapshot {
    critical_section::with(|cs| STATUS.borrow(cs).get())
}

fn publish(status: Status, ip: Option<Ipv4Addr>, rssi: Option<i32>) {
    critical_section::with(|cs| {
        let snapshot = STATUS.borrow(cs);
        snapshot.set(Snapshot {
            status,
            ip,
            rssi,
            ..snapshot.get()
        });
    });
}

pub fn start(spawner: Spawner, wifi: WIFI<'static>) {
    let Some((ssid, password)) = CREDENTIALS else {
        println!("Wi-Fi: not configured");
        return;
    };

    let (Ok(ssid), Ok(password)) = (ssid.try_into(), password.try_into()) else {
        publish(Status::Disconnected, None, None);
        println!("Wi-Fi: credential conversion failed");
        return;
    };
    let station = StationConfig::default()
        .with_ssid(ssid)
        .with_authentication(AuthenticationMethodConfig::Wpa2Personal(password));
    let config = ControllerConfig::default().with_initial_config(Config::Station(station));
    let Ok(controller) = WifiController::new(wifi, config) else {
        publish(Status::Disconnected, None, None);
        println!("Wi-Fi: station initialisation failed");
        return;
    };

    static RESOURCES: StaticCell<StackResources<2>> = StaticCell::new();
    let rng = Rng::new();
    let seed = u64::from(rng.random()) << 32 | u64::from(rng.random());
    let (stack, runner) = embassy_net::new(
        Interface::station(),
        embassy_net::Config::dhcpv4(Default::default()),
        RESOURCES.init(StackResources::new()),
        seed,
    );
    publish(Status::Connecting, None, None);
    spawner.spawn(dhcp(runner).expect("single network runner"));
    spawner.spawn(connection(controller, stack).expect("single station controller"));
    spawner.spawn(crate::http::serve(stack).expect("single HTTP server"));
}

#[embassy_executor::task]
async fn dhcp(mut runner: Runner<'static, Interface>) {
    runner.run().await;
}

#[embassy_executor::task]
async fn connection(mut controller: WifiController<'static>, stack: Stack<'static>) {
    let mut retry = Retry::default();
    let mut attempt = Status::Connecting;
    let mut reconnections = Reconnections::default();
    loop {
        publish(attempt, None, None);
        println!("Wi-Fi: {}", attempt.label());
        if controller.connect_async().await.is_ok() {
            println!("Wi-Fi: associated, waiting for DHCP");
            let mut previous_ip = None;
            reconnections.associated();
            while controller.is_connected() {
                // The net runner can briefly retain an old lease until it processes link-down.
                let ip = if stack.is_link_up() {
                    stack.config_v4().map(|config| config.address.address())
                } else {
                    None
                };
                if ip != previous_ip {
                    if let Some(ip) = ip {
                        println!("Wi-Fi: DHCP IPv4 {}", ip);
                        retry.connected();
                        let count = reconnections.lease_acquired();
                        critical_section::with(|cs| {
                            let snapshot = STATUS.borrow(cs);
                            snapshot.set(Snapshot {
                                reconnections: count,
                                ..snapshot.get()
                            });
                        });
                    } else {
                        println!("Wi-Fi: DHCP lease unavailable");
                    }
                    previous_ip = ip;
                }
                let status = if ip.is_some() {
                    Status::Connected
                } else {
                    attempt
                };
                publish(status, ip, controller.rssi().ok());
                if with_timeout(
                    Duration::from_secs(1),
                    controller.wait_for_disconnect_async(),
                )
                .await
                .is_ok()
                {
                    break;
                }
            }
            println!("Wi-Fi: disconnected");
        } else {
            println!("Wi-Fi: association failed");
        }

        publish(Status::Disconnected, None, None);
        let seconds = retry.after_failure();
        println!("Wi-Fi: retry in {} s", seconds);
        Timer::after_secs(seconds).await;
        attempt = Status::Reconnecting;
    }
}

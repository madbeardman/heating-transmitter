//! One bounded asynchronous HTTP connection on the station's local network.

use core::fmt::Write;

use embassy_futures::select::{Either, select};
use embassy_net::{Stack, tcp::TcpSocket};
use embassy_time::{Duration, Timer, with_timeout};
use esp_hal::time::Instant;
use esp_println::println;
use heapless::String;

use crate::{
    battery, display,
    http_protocol::{self as protocol, Diagnostics, Failure, Heap, Route},
    wifi,
};

const PORT: u16 = 80;
const ACCEPT_WINDOW: Duration = Duration::from_secs(10);
const READ_DEADLINE: Duration = Duration::from_secs(3);
const SEND_DEADLINE: Duration = Duration::from_secs(2);
const RESET_DEADLINE: Duration = Duration::from_millis(150);

#[embassy_executor::task]
pub async fn serve(stack: Stack<'static>) {
    let mut rx = [0; 512];
    let mut tx = [0; 768];
    loop {
        stack.wait_config_up().await;
        println!("HTTP: listening on TCP {}", PORT);

        while stack.is_config_up() {
            let mut socket = TcpSocket::new(stack, &mut rx, &mut tx);
            let connection = async {
                match with_timeout(ACCEPT_WINDOW, socket.accept(PORT)).await {
                    Ok(Ok(())) => handle(&mut socket, stack).await,
                    Ok(Err(_)) => {
                        println!("HTTP: listener setup failed, retrying");
                        Timer::after_secs(1).await;
                    }
                    Err(_) => reset(&mut socket).await,
                }
            };
            if let Either::Second(()) = select(connection, stack.wait_config_down()).await {
                break;
            }
        }

        println!("HTTP: waiting for network");
    }
}

async fn handle(socket: &mut TcpSocket<'_>, stack: Stack<'_>) {
    let mut request = [0; protocol::REQUEST_LIMIT];
    let mut length = 0;
    let receive = async {
        loop {
            let count = socket.read(&mut request[length..]).await.ok()?;
            if count == 0 {
                return None;
            }
            length += count;
            if let Some(route) = protocol::request(&request[..length]) {
                return Some(route);
            }
        }
    };
    let Ok(Some(route)) = with_timeout(READ_DEADLINE, receive).await else {
        reset(socket).await;
        return;
    };

    let mut json = String::<512>::new();
    let (status, body, allow) = match route {
        Ok(Route::Health) => ("200 OK", protocol::HEALTH, ""),
        Ok(route) => match render(&mut json, route, stack) {
            Ok(()) => ("200 OK", json.as_str(), ""),
            Err(_) => {
                println!("HTTP: response exceeded buffer");
                (
                    "500 Internal Server Error",
                    r#"{"error":"internal_error"}"#,
                    "",
                )
            }
        },
        Err(error) => {
            let allow = if error == Failure::MethodNotAllowed {
                "Allow: GET\r\n"
            } else {
                ""
            };
            (error.status(), error.body(), allow)
        }
    };

    let mut header = String::<256>::new();
    let formatted = write!(
        header,
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\n{allow}\r\n",
        body.len()
    );
    if formatted.is_err() {
        println!("HTTP: response headers exceeded buffer");
        reset(socket).await;
        return;
    }

    let send = async {
        send_all(socket, header.as_bytes()).await?;
        if !request[..length].starts_with(b"HEAD ") {
            send_all(socket, body.as_bytes()).await?;
        }
        socket.close();
        socket.flush().await.map_err(|_| ())
    };
    if !matches!(with_timeout(SEND_DEADLINE, send).await, Ok(Ok(()))) {
        reset(socket).await;
    }
}

async fn send_all(socket: &mut TcpSocket<'_>, mut bytes: &[u8]) -> Result<(), ()> {
    while !bytes.is_empty() {
        let written = socket.write(bytes).await.map_err(|_| ())?;
        if written == 0 {
            return Err(());
        }
        bytes = &bytes[written..];
    }
    Ok(())
}

async fn reset(socket: &mut TcpSocket<'_>) {
    socket.abort();
    let _ = with_timeout(RESET_DEADLINE, socket.flush()).await;
}

fn render(out: &mut impl Write, route: Route, stack: Stack<'_>) -> core::fmt::Result {
    let wifi = wifi::snapshot();
    match route {
        Route::Thermostat => {
            let (latest, live) = crate::radio::thermostat();
            protocol::thermostat_json(
                out,
                latest,
                live,
                Instant::now().duration_since_epoch().as_micros(),
            )
        }
        Route::Status => protocol::status_json(
            out,
            Instant::now().duration_since_epoch().as_secs(),
            match wifi.status {
                wifi::Status::NotConfigured => "not_configured",
                wifi::Status::Connecting => "connecting",
                wifi::Status::Connected => "connected",
                wifi::Status::Disconnected => "disconnected",
                wifi::Status::Reconnecting => "reconnecting",
            },
            battery::snapshot(),
            crate::radio::snapshot(),
        ),
        Route::Diagnostics => {
            let heap = esp_alloc::HEAP.stats();
            Diagnostics {
                ip: stack.config_v4().map(|config| config.address.address()),
                rssi: wifi.rssi,
                heap: (heap.size != 0).then_some(Heap {
                    total: heap.size,
                    used: heap.current_usage,
                    peak: heap.max_usage,
                }),
                reconnections: wifi.reconnections,
                backlight_on: display::backlight_on(),
            }
            .json(out, crate::radio::snapshot())
        }
        Route::Health => out.write_str(protocol::HEALTH),
    }
}

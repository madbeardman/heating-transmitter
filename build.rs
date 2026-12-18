use std::{env, fs, io, path::Path};

fn read_value(name: &str) -> Option<String> {
    let path = Path::new("wifi.local").join(name);
    match fs::read_to_string(path) {
        Ok(mut value) => {
            if value.ends_with('\n') {
                value.pop();
                if value.ends_with('\r') {
                    value.pop();
                }
            }
            Some(value)
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(_) => panic!("Wi-Fi configuration: cannot read UTF-8 {name} file"),
    }
}

fn main() {
    println!("cargo:rerun-if-changed=wifi.local");
    let credentials = match (read_value("ssid"), read_value("password")) {
        (None, None) => "None".to_owned(),
        (Some(ssid), Some(password)) => {
            assert!(
                (1..=32).contains(&ssid.len())
                    && !ssid.contains(['\0', '\n', '\r'])
                    && ssid != "YOUR_2_4_GHZ_SSID",
                "Wi-Fi configuration: set a valid SSID of 1–32 UTF-8 bytes"
            );
            assert!(
                (8..=63).contains(&password.len())
                    && password.bytes().all(|byte| (32..=126).contains(&byte))
                    && password != "YOUR_WPA2_PASSWORD",
                "Wi-Fi configuration: set a WPA2 passphrase of 8–63 printable ASCII bytes"
            );
            format!("Some(({ssid:?}, {password:?}))")
        }
        _ => panic!("Wi-Fi configuration: both ssid and password files are required"),
    };
    let output = Path::new(&env::var_os("OUT_DIR").expect("Cargo output directory"))
        .join("wifi_credentials.rs");
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    use std::io::Write;
    writeln!(
        options
            .open(output)
            .expect("open Wi-Fi build configuration"),
        "const CREDENTIALS: Option<(&str, &str)> = {credentials};"
    )
    .expect("write Wi-Fi build configuration");
}

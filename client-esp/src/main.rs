mod i2s;

use std::cell::RefCell;
use std::fmt::Write;
use std::io;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use bounce_client_core::link::{Backoff, Link};
use bounce_client_core::player::Output;
use bounce_client_core::telemetry::{ForwardLayer, LogBuffer};
use bounce_client_core::transport::{Resolver, Tcp};
use bounce_client_core::Device;
use bounce_common::audio::{AudioFormat, Codec};
use bounce_common::ids::{BootId, ClientId};
use bounce_common::update::Target;
use esp_idf_svc::eventloop::EspSystemEventLoop;
use esp_idf_svc::hal::gpio::AnyIOPin;
use esp_idf_svc::hal::i2s::config::{
    Config, DataBitWidth, SlotMode, StdClkConfig, StdConfig, StdGpioConfig, StdSlotConfig,
};
use esp_idf_svc::hal::i2s::I2sDriver;
use esp_idf_svc::hal::peripherals::Peripherals;
use esp_idf_svc::nvs::EspDefaultNvsPartition;
use esp_idf_svc::wifi::{AuthMethod, BlockingWifi, ClientConfiguration, Configuration, EspWifi};
use tracing::{info, warn};
use tracing_subscriber::filter::LevelFilter;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;
use tracing_subscriber::{fmt, Layer};

use crate::i2s::I2sOutput;

const SSID: &str = env!("BOUNCE_WIFI_SSID");
const PASSWORD: &str = env!("BOUNCE_WIFI_PASSWORD");
const SERVER: &str = env!("BOUNCE_SERVER");

const MAC_ID_PREFIX: &str = "e5900000000000000000";

const LOG_CAPACITY: usize = 256;

const FORMAT: AudioFormat = AudioFormat {
    sample_rate: 48_000,
    channels: 2,
    codec: Codec::PcmS16Le,
};

fn main() {
    esp_idf_svc::sys::link_patches();
    let _ = bounce_client_core::clock::now();
    let server: SocketAddr = SERVER.parse().expect("BOUNCE_SERVER is <ip>:<port>");
    let peripherals = Peripherals::take().expect("peripherals are taken once");
    let sysloop = EspSystemEventLoop::take().expect("the system event loop");
    let nvs = EspDefaultNvsPartition::take().expect("the default NVS partition");

    let mut wifi = BlockingWifi::wrap(
        EspWifi::new(peripherals.modem, sysloop.clone(), Some(nvs)).expect("Wi-Fi driver"),
        sysloop,
    )
    .expect("Wi-Fi event loop");
    wifi.set_configuration(&Configuration::Client(ClientConfiguration {
        ssid: SSID.try_into().expect("SSID fits in 32 bytes"),
        password: PASSWORD.try_into().expect("password fits in 64 bytes"),
        auth_method: AuthMethod::WPA2Personal,
        ..Default::default()
    }))
    .expect("Wi-Fi configuration");
    wifi.start().expect("Wi-Fi start");
    let mac = wifi.wifi().sta_netif().get_mac().expect("the station MAC");
    let boot = boot_id();
    let logs = Arc::new(Mutex::new(LogBuffer::new(boot, LOG_CAPACITY)));
    tracing_subscriber::registry()
        .with(fmt::layer().with_ansi(false).with_filter(LevelFilter::INFO))
        .with(ForwardLayer::new(logs.clone()))
        .init();

    let pins = peripherals.pins;
    let driver = I2sDriver::new_std_tx(
        peripherals.i2s0,
        &StdConfig::new(
            Config::new().auto_clear(true),
            StdClkConfig::from_sample_rate_hz(FORMAT.sample_rate),
            StdSlotConfig::philips_slot_default(DataBitWidth::Bits16, SlotMode::Stereo),
            StdGpioConfig::default(),
        ),
        pins.gpio4,
        pins.gpio6,
        Option::<AnyIOPin>::None,
        pins.gpio5,
    )
    .expect("I2S0 on GPIO 4 (BCLK), 5 (LRC) and 6 (DIN)");
    let output = I2sOutput::new(driver, FORMAT);

    let client = client_id(mac);
    let hello = bounce_client_core::hello(
        client,
        boot,
        Target::Esp32S3,
        format!("bounce-{}", hex(&mac)),
        output.devices(),
    );
    info!(client = ?hello.client, boot = hello.boot.0, %server, "starting");
    let device = Device::new(output, logs);
    let server = JoinWifiThen {
        wifi: RefCell::new(wifi),
        server,
    };
    Link::new(Tcp, server, Backoff::default(), hello, device).run()
}

struct JoinWifiThen {
    wifi: RefCell<BlockingWifi<EspWifi<'static>>>,
    server: SocketAddr,
}

impl Resolver for JoinWifiThen {
    fn resolve(&self) -> io::Result<SocketAddr> {
        let mut wifi = self.wifi.borrow_mut();
        if !wifi.is_connected().map_err(io::Error::other)? {
            info!(ssid = SSID, "joining Wi-Fi");
            wifi.connect().map_err(io::Error::other)?;
        }
        if let Err(error) = wifi.wait_netif_up() {
            warn!(%error, "no IP address yet");
            return Err(io::Error::other(error));
        }
        Ok(self.server)
    }
}

fn client_id(mac: [u8; 6]) -> ClientId {
    ClientId::parse(&format!("{MAC_ID_PREFIX}{}", hex(&mac))).expect("32 lowercase hex digits")
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut out, b| {
        let _ = write!(out, "{b:02x}");
        out
    })
}

/// Called after Wi-Fi starts: before that, the hardware RNG has no RF
/// noise to draw on.
fn boot_id() -> BootId {
    let high = u64::from(unsafe { esp_idf_svc::sys::esp_random() });
    let low = u64::from(unsafe { esp_idf_svc::sys::esp_random() });
    BootId(high << 32 | low)
}

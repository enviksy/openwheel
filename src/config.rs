use serde::Deserialize;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Deserialize)]
pub struct Config {
    #[serde(default)]
    pub xplane: XPlaneConfig,
    #[serde(default)]
    pub device: DeviceConfig,
    #[serde(default)]
    pub throttle: ThrottleConfig,
    #[serde(default)]
    pub ui: UiConfig,
    #[serde(default)]
    pub logging: LoggingConfig,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Deserialize)]
pub struct XPlaneConfig {
    pub ip: String,
    pub port: u16,
    pub send_rate_hz: u32,
    pub receive_rate_hz: u32,
    #[serde(default = "default_true")]
    pub send_throttle: bool,
}

impl Default for XPlaneConfig {
    fn default() -> Self {
        Self {
            ip: "127.0.0.1".to_string(),
            port: 49000,
            send_rate_hz: 60,
            receive_rate_hz: 30,
            send_throttle: true,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct DeviceConfig {
    pub path: String,
    pub ff_gain: u8,
    pub poll_interval_us: u64,
}

impl Default for DeviceConfig {
    fn default() -> Self {
        Self {
            path: "".to_string(),
            ff_gain: 80,
            poll_interval_us: 2000,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThrottleCurve {
    Linear,
    Exponential,
    Scurve,
}

fn default_p() -> f64 {
    1.0
}

fn default_d() -> f64 {
    8.0
}

#[derive(Debug, Clone, Deserialize)]
pub struct ThrottleConfig {
    pub curve: ThrottleCurve,
    pub exponent: f64,
    pub scurve_midpoint: f64,
    pub scurve_steepness: f64,
    pub dead_zone_degrees: f64,
    pub rotation_range: f64,
    pub invert: bool,
    #[serde(default = "default_p")]
    pub servo_p: f64,
    #[serde(default = "default_d")]
    pub servo_d: f64,
}

impl Default for ThrottleConfig {
    fn default() -> Self {
        Self {
            curve: ThrottleCurve::Linear,
            exponent: 2.0,
            scurve_midpoint: 0.5,
            scurve_steepness: 6.0,
            dead_zone_degrees: 5.0,
            rotation_range: 900.0,
            invert: false,
            servo_p: 1.0,
            servo_d: 8.0,
        }
    }
}

impl ThrottleConfig {
    pub fn throttle_curve_map(&self, normalized: f64) -> f64 {
        match self.curve {
            ThrottleCurve::Linear => normalized,
            ThrottleCurve::Exponential => normalized.powf(self.exponent),
            ThrottleCurve::Scurve => {
                let val = 1.0 / (1.0 + (-self.scurve_steepness * (normalized - self.scurve_midpoint)).exp());
                
                let min = 1.0 / (1.0 + (-self.scurve_steepness * (0.0 - self.scurve_midpoint)).exp());
                let max = 1.0 / (1.0 + (-self.scurve_steepness * (1.0 - self.scurve_midpoint)).exp());
                (val - min) / (max - min)
            }
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct UiConfig {
    pub refresh_rate_hz: u32,
}

impl Default for UiConfig {
    fn default() -> Self {
        Self {
            refresh_rate_hz: 60,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct LoggingConfig {
    pub level: String,
}

impl Default for LoggingConfig {
    fn default() -> Self {
        Self {
            level: "info".to_string(),
        }
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            xplane: XPlaneConfig::default(),
            device: DeviceConfig::default(),
            throttle: ThrottleConfig::default(),
            ui: UiConfig::default(),
            logging: LoggingConfig::default(),
        }
    }
}

impl Config {
    pub fn load(path: &str) -> Result<Config, Box<dyn std::error::Error>> {
        let contents = fs::read_to_string(path)?;
        let config: Config = toml::from_str(&contents)?;
        Ok(config)
    }

    pub fn load_or_default() -> Self {
        if Path::new("config.toml").exists() {
            match Self::load("config.toml") {
                Ok(config) => config,
                Err(e) => {
                    log::error!("Failed to parse config.toml, using defaults: {}", e);
                    Config::default()
                }
            }
        } else {
            Config::default()
        }
    }
}

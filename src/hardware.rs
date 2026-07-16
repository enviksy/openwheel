use evdev::{Device, EventType, FFEffectData, FFEffectCode, InputEvent, FFEnvelope, AbsoluteAxisCode, FFEffect};
use std::fs;
use std::path::Path;

pub struct G29Device {
    input_device: Device,
    pub device_path: String,
    left_effect: Option<FFEffect>,
    right_effect: Option<FFEffect>,
    current_direction: i8, 
}

impl G29Device {
    pub fn detect(configured_path: &str) -> Result<String, Box<dyn std::error::Error>> {
        if !configured_path.is_empty() {
            return Ok(configured_path.to_string());
        }

        let dir = "/dev/input/by-id/";
        if let Ok(entries) = fs::read_dir(dir) {
            for entry in entries.flatten() {
                let name = entry.file_name();
                let name_str = name.to_string_lossy();
                if name_str.contains("Logitech_G29") && name_str.contains("event-joystick") {
                    if let Some(path) = entry.path().to_str() {
                        return Ok(path.to_string());
                    }
                }
            }
        }

        Err("G29 not found. Please specify device.path in config.toml or ensure device is connected.".into())
    }

    pub fn open(path: &str) -> Result<Self, Box<dyn std::error::Error>> {
        let mut input_device = Device::open(path)?;

        if let Some(features) = input_device.supported_ff() {
            if !features.contains(FFEffectCode::FF_CONSTANT) {
                log::warn!("Device at {} does not report FF_CONSTANT support.", path);
            }
        } else {
            log::warn!("Device at {} does not support force feedback.", path);
        }

        
        
        input_device.set_nonblocking(true)?;

        
        
        
        

        let mut create_effect = |direction: u16| {
            let effect_data = FFEffectData {
                direction,
                trigger: evdev::FFTrigger { button: 0, interval: 0 },
                replay: evdev::FFReplay { length: 0xFFFF, delay: 0 },
                kind: evdev::FFEffectKind::Constant {
                    level: 32767,
                    envelope: FFEnvelope {
                        attack_length: 0,
                        attack_level: 0,
                        fade_length: 0,
                        fade_level: 0,
                    },
                },
            };
            input_device.upload_ff_effect(effect_data)
        };

        
        
        let left_effect = match create_effect(0xC000) {
            Ok(e) => Some(e),
            Err(e) => { log::error!("Failed to upload left effect: {}", e); None }
        };
        let right_effect = match create_effect(0x4000) {
            Ok(e) => Some(e),
            Err(e) => { log::error!("Failed to upload right effect: {}", e); None }
        };

        
        let autocenter_event = InputEvent::new(
            EventType::FORCEFEEDBACK.0,
            FFEffectCode::FF_AUTOCENTER.0,
            0,
        );
        let _ = input_device.send_events(&[autocenter_event]);

        Ok(Self {
            input_device,
            device_path: path.to_string(),
            left_effect,
            right_effect,
            current_direction: 0,
        })
    }

    pub fn read_wheel_angle(&mut self) -> Option<f64> {
        let mut angle = None;
        if let Ok(events) = self.input_device.fetch_events() {
            for ev in events {
                if ev.event_type() == EventType::ABSOLUTE && ev.code() == AbsoluteAxisCode::ABS_X.0 {
                    let raw = ev.value();
                    angle = Some(raw as f64 / 65535.0 * 900.0);
                }
            }
        }
        angle
    }

    pub fn set_force(&mut self, strength_percent: f64) -> Result<(), Box<dyn std::error::Error>> {
        let strength = strength_percent.clamp(-100.0, 100.0);
        
        let new_dir = if strength < -0.1 {
            -1
        } else if strength > 0.1 {
            1
        } else {
            0
        };

        let mut events = Vec::new();

        
        let gain_value = ((strength.abs() / 100.0) * 65535.0) as i32;
        events.push(InputEvent::new(
            EventType::FORCEFEEDBACK.0,
            FFEffectCode::FF_GAIN.0,
            gain_value,
        ));

        if new_dir != self.current_direction {
            
            if self.current_direction == -1 {
                if let Some(ref e) = self.left_effect {
                    events.push(InputEvent::new(EventType::FORCEFEEDBACK.0, e.id(), 0));
                }
            } else if self.current_direction == 1 {
                if let Some(ref e) = self.right_effect {
                    events.push(InputEvent::new(EventType::FORCEFEEDBACK.0, e.id(), 0));
                }
            }

            
            if new_dir == -1 {
                if let Some(ref e) = self.left_effect {
                    events.push(InputEvent::new(EventType::FORCEFEEDBACK.0, e.id(), 1));
                }
            } else if new_dir == 1 {
                if let Some(ref e) = self.right_effect {
                    events.push(InputEvent::new(EventType::FORCEFEEDBACK.0, e.id(), 1));
                }
            }

            self.current_direction = new_dir;
        }

        if !events.is_empty() {
            self.input_device.send_events(&events)?;
        }

        Ok(())
    }

    pub fn stop_force(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        self.set_force(0.0)
    }

    pub fn set_gain(&mut self, _gain: u16) -> Result<(), Box<dyn std::error::Error>> {
        
        Ok(())
    }

    pub fn get_current_angle(&self) -> f64 {
        if let Ok(mut absinfo_iter) = self.input_device.get_absinfo() {
            if let Some((_, absinfo)) = absinfo_iter.find(|(axis, _)| axis.0 == AbsoluteAxisCode::ABS_X.0) {
                return absinfo.value() as f64 / 65535.0 * 900.0;
            }
        }
        0.0
    }
}

impl Drop for G29Device {
    fn drop(&mut self) {
        let _ = self.stop_force();
        let _ = self.input_device.ungrab();
    }
}

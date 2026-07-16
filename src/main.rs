



mod config;
mod hardware;
mod state;
mod ui;
mod xplane;

use crate::config::Config;
use crate::hardware::G29Device;
use crate::state::{new_shared_state, SharedState};
use crate::ui::{draw_ui, handle_input, restore_terminal, setup_terminal};
use crate::xplane::XPlaneClient;

use log::{error, info, warn};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[tokio::main]
async fn main() {
    
    let config = Config::load_or_default();
    let log_level = match config.logging.level.as_str() {
        "debug" => log::LevelFilter::Debug,
        "warn" => log::LevelFilter::Warn,
        "error" => log::LevelFilter::Error,
        _ => log::LevelFilter::Info,
    };

    
    
    env_logger::Builder::new().filter_level(log_level).init();

    info!("OpenWheel Alpha v0.1.0 starting...");
    info!("Config loaded: {:?}", config);

    
    let state = new_shared_state();

    
    let g29 = match G29Device::detect(&config.device.path) {
        Ok(path) => {
            info!("G29 detected at: {}", path);
            match G29Device::open(&path) {
                Ok(mut dev) => {
                    
                    if let Err(e) = dev.set_gain(config.device.ff_gain as u16) {
                        warn!("Failed to set FF gain: {}", e);
                    }
                    let initial_angle = dev.get_current_angle();
                    {
                        let mut s = state.lock().unwrap();
                        s.g29_connected = true;
                        s.wheel_angle_deg = initial_angle;
                    }
                    info!("G29 opened successfully with initial angle: {:.1}°", initial_angle);
                    Some(Arc::new(Mutex::new(dev)))
                }
                Err(e) => {
                    error!("Failed to open G29: {}", e);
                    error!("Continuing without G29 — UI only mode");
                    None
                }
            }
        }
        Err(e) => {
            error!("G29 not found: {}", e);
            error!("Continuing without G29 — UI only mode");
            None
        }
    };

    
    let xplane = match XPlaneClient::new(&config.xplane.ip, config.xplane.port) {
        Ok(client) => {
            info!(
                "X-Plane UDP client bound, target {}:{}",
                config.xplane.ip, config.xplane.port
            );
            Some(Arc::new(Mutex::new(client)))
        }
        Err(e) => {
            error!("Failed to create X-Plane UDP client: {}", e);
            None
        }
    };

    
    if let Some(ref xp) = xplane {
        let mut client = xp.lock().unwrap();
        if let Err(e) = client.subscribe_datarefs() {
            warn!("Failed to subscribe to X-Plane datarefs: {}", e);
        }
    }

    
    let config = Arc::new(config);

    
    if let Some(ref g29_dev) = g29 {
        let g29_clone = Arc::clone(g29_dev);
        let state_clone = Arc::clone(&state);
        let config_clone = Arc::clone(&config);
        let poll_us = config.device.poll_interval_us;

        tokio::spawn(async move {
            input_loop(g29_clone, state_clone, config_clone, poll_us).await;
        });
    }

    
    if let Some(ref xp_client) = xplane {
        let xp_clone = Arc::clone(xp_client);
        let state_clone = Arc::clone(&state);
        let send_interval =
            Duration::from_micros(1_000_000 / config.xplane.send_rate_hz as u64);
        let send_throttle = config.xplane.send_throttle;

        tokio::spawn(async move {
            network_loop(xp_clone, state_clone, send_interval, send_throttle).await;
        });
    }

    
    if let Some(ref g29_dev) = g29 {
        let g29_clone = Arc::clone(g29_dev);
        let state_clone = Arc::clone(&state);
        let config_clone = config.clone();

        tokio::spawn(async move {
            feedback_loop(g29_clone, state_clone, config_clone).await;
        });
    }

    
    let ui_interval = Duration::from_micros(1_000_000 / config.ui.refresh_rate_hz as u64);
    if let Err(e) = run_ui(Arc::clone(&state), ui_interval).await {
        error!("TUI error: {}", e);
    }

    
    info!("Shutting down...");

    
    if let Some(ref g29_dev) = g29 {
        let mut dev = g29_dev.lock().unwrap();
        let _ = dev.stop_force();
    }

    
    if let Some(ref xp_client) = xplane {
        let mut client = xp_client.lock().unwrap();
        let _ = client.unsubscribe_datarefs();
    }

    info!("OpenWheel shut down cleanly.");
}






async fn input_loop(
    g29: Arc<Mutex<G29Device>>,
    state: SharedState,
    config: Arc<Config>,
    poll_us: u64,
) {
    let interval = Duration::from_micros(poll_us);
    let mut poll_count: u64 = 0;
    let mut poll_timer = Instant::now();

    loop {
        
        {
            let s = state.lock().unwrap();
            if s.should_quit {
                break;
            }
        }

        
        let angle = {
            let mut dev = g29.lock().unwrap();
            dev.read_wheel_angle()
        };

        if let Some(angle_deg) = angle {
            let mut s = state.lock().unwrap();
            s.wheel_angle_deg = angle_deg;

            
            let rotation_range = config.throttle.rotation_range;
            let dead_zone = config.throttle.dead_zone_degrees;

            
            let effective_angle = (angle_deg - dead_zone).max(0.0);
            let effective_range = (rotation_range - 2.0 * dead_zone).max(1.0);
            let normalized = (effective_angle / effective_range).clamp(0.0, 1.0);

            
            let curved = config.throttle.throttle_curve_map(normalized);

            
            let throttle = if config.throttle.invert {
                1.0 - curved
            } else {
                curved
            };

            s.throttle_percent = throttle * 100.0;
            s.last_input_time = Instant::now();
        }

        
        poll_count += 1;
        let elapsed = poll_timer.elapsed();
        if elapsed >= Duration::from_secs(1) {
            let hz = poll_count as f64 / elapsed.as_secs_f64();
            state.lock().unwrap().input_poll_hz = hz;
            poll_count = 0;
            poll_timer = Instant::now();
        }

        tokio::time::sleep(interval).await;
    }
}

async fn network_loop(xplane: Arc<Mutex<XPlaneClient>>, state: SharedState, send_interval: Duration, send_throttle: bool) {
    let mut last_send = Instant::now();
    let mut last_subscribe_time = Instant::now() - Duration::from_secs(10);

    loop {
        
        {
            let s = state.lock().unwrap();
            if s.should_quit {
                break;
            }
        }

        
        {
            let mut s = state.lock().unwrap();
            if s.force_disconnect {
                s.force_disconnect = false;
                s.xplane_connected = false;
                let mut client = xplane.lock().unwrap();
                let _ = client.unsubscribe_datarefs();
                info!("Disconnected from X-Plane (user request)");
            }
            if s.force_connect || (!s.xplane_connected && last_subscribe_time.elapsed().as_secs() > 2) {
                if s.force_connect {
                    info!("User requested X-Plane connection");
                }
                s.force_connect = false;
                let mut client = xplane.lock().unwrap();
                if let Err(e) = client.subscribe_datarefs() {
                    warn!("Failed to subscribe to datarefs: {}", e);
                } else {
                    last_subscribe_time = Instant::now();
                }
            }
            if s.force_reset {
                s.force_reset = false;
                s.reset();
                info!("State reset (user request)");
            }
            if s.force_disconnect_at {
                s.force_disconnect_at = false;
                let mut client = xplane.lock().unwrap();
                if let Err(e) = client.disable_autothrottle() {
                    warn!("Failed to disable autothrottle on X-Plane: {}", e);
                }
            }
        }

        let now = Instant::now();

        
        if now.duration_since(last_send) >= send_interval {
            let (throttle_ratio, autothrottle_enabled) = {
                let s = state.lock().unwrap();
                ((s.throttle_percent / 100.0) as f32, s.autothrottle_enabled)
            };

            let send_time = Instant::now();
            if send_throttle && !autothrottle_enabled {
                let mut client = xplane.lock().unwrap();
                if let Err(e) = client.send_throttle(throttle_ratio) {
                    warn!("Failed to send throttle to X-Plane: {}", e);
                }
            }

            
            {
                let mut s = state.lock().unwrap();
                s.last_network_time = send_time;
            }

            last_send = now;
        }

        
        {
            let mut client = xplane.lock().unwrap();
            match client.receive_data() {
                Ok(Some(data)) => {
                    let recv_time = Instant::now();
                    let mut s = state.lock().unwrap();

                    if let Some(n1) = data.n1_percent {
                        s.n1_percent = n1 as f64;
                        
                        
                        s.load_percent = (n1 as f64).clamp(0.0, 100.0);
                    }
                    if let Some(readback) = data.throttle_readback {
                        s.throttle_readback = readback as f64;
                    }
                    if let Some(ate) = data.autothrottle_enabled {
                        
                        s.autothrottle_enabled = ate > 0.5;
                    }

                    
                    let latency = recv_time.duration_since(s.last_network_time);
                    s.latency_ms = latency.as_secs_f64() * 1000.0;

                    if s.latency_ms > 15.0 {
                        
                    }

                    s.xplane_connected = true;
                }
                Ok(None) => {
                    
                    let mut s = state.lock().unwrap();
                    s.xplane_connected = client.is_connected();

                    
                    if !s.xplane_connected {
                        s.load_percent = 0.0;
                        s.ff_strength = 0.0;
                    }
                }
                Err(e) => {
                    warn!("Error receiving X-Plane data: {}", e);
                }
            }
        }

        
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
}


async fn feedback_loop(g29: Arc<Mutex<G29Device>>, state: SharedState, config: Arc<Config>) {
    let interval = Duration::from_millis(5); 
    let mut test_mode_start: Option<Instant> = None;
    let mut last_angle = 0.0;
    let mut override_ticks = 0;

    loop {
        
        {
            let s = state.lock().unwrap();
            if s.should_quit {
                break;
            }
        }

        let (throttle_readback, connected, test_mode, wheel_angle_deg, autothrottle_enabled) = {
            let s = state.lock().unwrap();
            (s.throttle_readback, s.xplane_connected, s.test_mode, s.wheel_angle_deg, s.autothrottle_enabled)
        };

        let strength = if test_mode {
            if test_mode_start.is_none() {
                test_mode_start = Some(Instant::now());
            }
            let elapsed = test_mode_start.unwrap().elapsed().as_secs_f64();
            
            
            if elapsed < 1.5 {
                100.0
            } 
            
            else if elapsed < 3.0 {
                -100.0
            } 
            
            else if elapsed < 6.0 {
                let error = 450.0 - wheel_angle_deg;
                
                -(error / 4.5).clamp(-100.0, 100.0)
            }
            
            else {
                state.lock().unwrap().test_mode = false;
                test_mode_start = None;
                0.0
            }
        } else if connected {
            test_mode_start = None;
            
            let velocity = wheel_angle_deg - last_angle;

            if autothrottle_enabled {
                
                let mut expected_normalized = throttle_readback;
                if config.throttle.invert {
                    expected_normalized = 1.0 - expected_normalized;
                }
                let target_angle = expected_normalized * config.throttle.rotation_range;
                
                
                let error = target_angle - wheel_angle_deg;
                
                
                
                if error.abs() > 15.0 {
                    override_ticks += 1;
                    if override_ticks > 100 {
                        let mut s = state.lock().unwrap();
                        s.force_disconnect_at = true;
                        log::info!("Pilot override detected! Disconnecting autothrottle...");
                    }
                } else {
                    override_ticks = 0;
                }

                let error_abs = error.abs();
                if error_abs < 1.0 {
                    0.0 
                } else {
                    
                    
                    let stiction_ramp = (error_abs - 1.0).min(5.0) / 5.0;
                    let min_force = 12.0 * stiction_ramp;
                    
                    
                    let p_gain = config.throttle.servo_p; 
                    let d_gain = config.throttle.servo_d; 
                    
                    let p_force = error * p_gain;
                    let d_force = velocity * d_gain;
                    
                    
                    let force = -(p_force - d_force);
                    
                    let compensated = force + force.signum() * min_force;
                    compensated.clamp(-100.0, 100.0)
                }
            } else {
                override_ticks = 0;
                
                
                
                let d_gain = config.throttle.servo_d;
                let force = velocity * d_gain;
                
                if force.abs() < 2.0 {
                    0.0
                } else {
                    force.clamp(-35.0, 35.0)
                }
            }
        } else {
            test_mode_start = None;
            override_ticks = 0;
            0.0
        };

        last_angle = wheel_angle_deg;

        {
            let mut dev = g29.lock().unwrap();
            if let Err(e) = dev.set_force(strength) {
                log::warn!("Failed to set FF force: {}", e);
            }
        }

        
        {
            let mut s = state.lock().unwrap();
            s.ff_strength = strength;
            s.last_ff_time = Instant::now();
        }

        tokio::time::sleep(interval).await;
    }
}


async fn run_ui(
    state: SharedState,
    frame_interval: Duration,
) -> Result<(), Box<dyn std::error::Error>> {
    let mut terminal = setup_terminal()?;
    let mut frame_count: u64 = 0;
    let mut fps_timer = Instant::now();

    loop {
        
        {
            let s = state.lock().unwrap();
            terminal.draw(|frame| {
                draw_ui(frame, &s);
            })?;
        }

        
        {
            let mut s = state.lock().unwrap();
            if handle_input(&mut s) {
                
                break;
            }
        }

        
        frame_count += 1;
        let elapsed = fps_timer.elapsed();
        if elapsed >= Duration::from_secs(1) {
            let fps = frame_count as f64 / elapsed.as_secs_f64();
            state.lock().unwrap().fps = fps;
            frame_count = 0;
            fps_timer = Instant::now();
        }

        
        {
            let s = state.lock().unwrap();
            if s.should_quit {
                break;
            }
        }

        tokio::time::sleep(frame_interval).await;
    }

    restore_terminal(&mut terminal)?;
    Ok(())
}

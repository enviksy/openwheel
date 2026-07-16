




use std::sync::{Arc, Mutex};
use std::time::Instant;









#[derive(Debug, Clone)]
pub struct AppState {
    
    
    pub wheel_angle_deg: f64,
    
    pub throttle_percent: f64,

    
    
    pub n1_percent: f64,
    
    pub load_percent: f64,
    
    pub throttle_readback: f64,

    
    
    pub ff_strength: f64,

    
    
    pub xplane_connected: bool,
    
    pub g29_connected: bool,
    
    pub autothrottle_enabled: bool,

    
    
    pub latency_ms: f64,
    
    pub fps: f64,
    
    pub input_poll_hz: f64,

    
    
    pub last_input_time: Instant,
    
    pub last_network_time: Instant,
    
    pub last_ff_time: Instant,

    
    
    pub should_quit: bool,
    
    pub force_disconnect: bool,
    
    pub force_connect: bool,
    
    pub force_reset: bool,
    
    pub test_mode: bool,
    
    pub force_disconnect_at: bool,
}

impl Default for AppState {
    fn default() -> Self {
        let now = Instant::now();
        Self {
            
            wheel_angle_deg: 0.0,
            throttle_percent: 0.0,

            
            n1_percent: 0.0,
            load_percent: 0.0,
            throttle_readback: 0.0,

            
            ff_strength: 0.0,

            
            xplane_connected: false,
            g29_connected: false,
            autothrottle_enabled: false,

            
            latency_ms: 0.0,
            fps: 0.0,
            input_poll_hz: 0.0,

            
            last_input_time: now,
            last_network_time: now,
            last_ff_time: now,

            
            should_quit: false,
            force_disconnect: false,
            force_connect: false,
            force_reset: false,
            test_mode: false,
            force_disconnect_at: false,
        }
    }
}

impl AppState {
    
    
    
    
    
    
    
    
    pub fn status_text(&self) -> &str {
        match (self.g29_connected, self.xplane_connected) {
            (true, true) => "Connected",
            (true, false) => "G29 Only",
            (false, true) => "X-Plane Only",
            (false, false) => "Disconnected",
        }
    }

    
    
    
    
    pub fn reset(&mut self) {
        let now = Instant::now();

        
        self.wheel_angle_deg = 0.0;
        self.throttle_percent = 0.0;
        self.n1_percent = 0.0;
        self.load_percent = 0.0;
        self.throttle_readback = 0.0;
        self.ff_strength = 0.0;
        self.autothrottle_enabled = false;
        self.force_disconnect_at = false;

        
        self.latency_ms = 0.0;
        self.fps = 0.0;
        self.input_poll_hz = 0.0;

        
        self.last_input_time = now;
        self.last_network_time = now;
        self.last_ff_time = now;

        
    }
}




pub type SharedState = Arc<Mutex<AppState>>;

/// Creates a new [`SharedState`] initialised with [`AppState::default()`].
pub fn new_shared_state() -> SharedState {
    Arc::new(Mutex::new(AppState::default()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_state_is_disconnected() {
        let state = AppState::default();
        assert_eq!(state.status_text(), "Disconnected");
        assert!(!state.should_quit);
    }

    #[test]
    fn status_text_reflects_connections() {
        let mut s = AppState::default();

        s.g29_connected = true;
        assert_eq!(s.status_text(), "G29 Only");

        s.xplane_connected = true;
        assert_eq!(s.status_text(), "Connected");

        s.g29_connected = false;
        assert_eq!(s.status_text(), "X-Plane Only");
    }

    #[test]
    fn reset_zeros_data_but_keeps_flags() {
        let mut s = AppState::default();
        s.throttle_percent = 42.0;
        s.n1_percent = 88.5;
        s.g29_connected = true;
        s.should_quit = false;
        s.force_disconnect = true;

        s.reset();

        assert_eq!(s.throttle_percent, 0.0);
        assert_eq!(s.n1_percent, 0.0);
        
        assert!(s.g29_connected);
        assert!(s.force_disconnect);
    }

    #[test]
    fn new_shared_state_is_usable() {
        let shared = new_shared_state();
        let guard = shared.lock().unwrap();
        assert_eq!(guard.status_text(), "Disconnected");
    }
}

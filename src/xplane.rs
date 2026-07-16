use log::warn;
use std::net::{SocketAddr, UdpSocket};
use std::time::Instant;

#[derive(Debug, Clone, Default)]
pub struct XPlaneData {
    pub n1_percent: Option<f32>,
    pub throttle_readback: Option<f32>,
    pub autothrottle_enabled: Option<f32>,
}

pub struct XPlaneClient {
    socket: UdpSocket,
    xplane_addr: SocketAddr,
    last_send_time: Instant,
    last_recv_time: Instant,
}

impl XPlaneClient {
    pub fn new(ip: &str, port: u16) -> Result<Self, Box<dyn std::error::Error>> {
        let socket = UdpSocket::bind("0.0.0.0:0")?;
        socket.set_nonblocking(true)?;
        let xplane_addr: SocketAddr = format!("{}:{}", ip, port).parse()?;

        Ok(Self {
            socket,
            xplane_addr,
            last_send_time: Instant::now(),
            last_recv_time: Instant::now(),
        })
    }

    pub fn send_throttle(&mut self, throttle_ratio: f32) -> Result<(), Box<dyn std::error::Error>> {
        let mut packet = [0u8; 509];
        
        packet[0..5].copy_from_slice(b"DREF\0");
        
        packet[5..9].copy_from_slice(&throttle_ratio.to_le_bytes());
        
        let dref_str = b"sim/cockpit2/engine/actuators/throttle_ratio_all\0";
        packet[9..9 + dref_str.len()].copy_from_slice(dref_str);

        self.socket.send_to(&packet, self.xplane_addr)?;
        self.last_send_time = Instant::now();
        Ok(())
    }

    pub fn subscribe_datarefs(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        
        self.send_rref(30, 0, "sim/cockpit2/engine/indicators/N1_percent[0]")?;
        
        self.send_rref(30, 1, "sim/cockpit2/engine/actuators/throttle_ratio[0]")?;
        
        self.send_rref(30, 2, "sim/cockpit2/autopilot/autothrottle_enabled")?;
        Ok(())
    }

    pub fn unsubscribe_datarefs(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        self.send_rref(0, 0, "sim/cockpit2/engine/indicators/N1_percent[0]")?;
        self.send_rref(0, 1, "sim/cockpit2/engine/actuators/throttle_ratio[0]")?;
        self.send_rref(0, 2, "sim/cockpit2/autopilot/autothrottle_enabled")?;
        Ok(())
    }

    fn send_rref(&mut self, freq: i32, index: i32, dref: &str) -> Result<(), Box<dyn std::error::Error>> {
        let mut packet = [0u8; 413];
        
        packet[0..5].copy_from_slice(b"RREF\0");
        
        packet[5..9].copy_from_slice(&freq.to_le_bytes());
        
        packet[9..13].copy_from_slice(&index.to_le_bytes());
        
        let dref_bytes = dref.as_bytes();
        let len = dref_bytes.len().min(400);
        packet[13..13 + len].copy_from_slice(&dref_bytes[..len]);

        self.socket.send_to(&packet, self.xplane_addr)?;
        Ok(())
    }

    pub fn receive_data(&mut self) -> Result<Option<XPlaneData>, Box<dyn std::error::Error>> {
        let mut buf = [0u8; 2048];
        match self.socket.recv_from(&mut buf) {
            Ok((size, _)) => {
                if size >= 5 && &buf[0..4] == b"RREF" {
                    self.last_recv_time = Instant::now();
                    let mut data = XPlaneData::default();
                    let mut offset = 5;

                    while offset + 8 <= size {
                        let mut idx_bytes = [0u8; 4];
                        idx_bytes.copy_from_slice(&buf[offset..offset + 4]);
                        let index = i32::from_le_bytes(idx_bytes);
                        
                        let mut val_bytes = [0u8; 4];
                        val_bytes.copy_from_slice(&buf[offset + 4..offset + 8]);
                        let value = f32::from_le_bytes(val_bytes);

                        match index {
                            0 => data.n1_percent = Some(value),
                            1 => data.throttle_readback = Some(value),
                            2 => data.autothrottle_enabled = Some(value),
                            _ => {}
                        }

                        offset += 8;
                    }
                    return Ok(Some(data));
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                
            }
            Err(e) => return Err(e.into()),
        }
        Ok(None)
    }

    pub fn is_connected(&self) -> bool {
        self.last_recv_time.elapsed().as_secs() < 3
    }

    pub fn disable_autothrottle(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        let mut packet = [0u8; 509];
        
        packet[0..5].copy_from_slice(b"DREF\0");
        
        let val: f32 = 0.0;
        packet[5..9].copy_from_slice(&val.to_le_bytes());
        
        let dref_str = b"sim/cockpit2/autopilot/autothrottle_enabled\0";
        packet[9..9 + dref_str.len()].copy_from_slice(dref_str);

        self.socket.send_to(&packet, self.xplane_addr)?;
        Ok(())
    }
}

use crate::state::AppState;
use crossterm::{
    event::{self, Event, KeyCode, KeyEventKind},
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
    ExecutableCommand,
};
use ratatui::{
    backend::CrosstermBackend,
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style, Stylize},
    text::{Line, Span},
    widgets::{Block, Borders, Gauge, Paragraph, Wrap},
    Frame, Terminal,
};
use std::io::Stdout;

pub fn setup_terminal() -> Result<Terminal<CrosstermBackend<Stdout>>, Box<dyn std::error::Error>> {
    enable_raw_mode()?;
    let mut stdout = std::io::stdout();
    stdout.execute(EnterAlternateScreen)?;
    let backend = CrosstermBackend::new(stdout);
    let terminal = Terminal::new(backend)?;
    Ok(terminal)
}

pub fn restore_terminal(terminal: &mut Terminal<CrosstermBackend<Stdout>>) -> Result<(), Box<dyn std::error::Error>> {
    disable_raw_mode()?;
    terminal.backend_mut().execute(LeaveAlternateScreen)?;
    terminal.show_cursor()?;
    Ok(())
}

pub fn draw_ui(frame: &mut Frame, state: &AppState) {
    let main_layout = Layout::vertical([
        Constraint::Length(3), 
        Constraint::Fill(1),   
        Constraint::Length(3), 
    ])
    .split(frame.area());

    
    let (status_text, status_color) = if state.test_mode {
        ("TEST MODE ACTIVE", Color::Magenta)
    } else {
        match state.status_text() {
            "Connected" => (state.status_text(), Color::Green),
            "Disconnected" => (state.status_text(), Color::Red),
            _ => (state.status_text(), Color::Yellow),
        }
    };
    
    let top_bar = Block::default().borders(Borders::ALL);
    let title_line = Line::from(vec![
        Span::styled(" ⚙ OpenWheel Alpha v0.1.0  |  Status: [", Style::default().fg(Color::White).add_modifier(Modifier::BOLD)),
        Span::styled(status_text, Style::default().fg(status_color).add_modifier(Modifier::BOLD)),
        Span::styled("] ", Style::default().fg(Color::White).add_modifier(Modifier::BOLD)),
    ]);
    frame.render_widget(Paragraph::new(title_line).block(top_bar), main_layout[0]);

    
    let middle_layout = Layout::horizontal([
        Constraint::Percentage(50),
        Constraint::Percentage(50),
    ])
    .split(main_layout[1]);

    
    let left_layout = Layout::vertical([
        Constraint::Percentage(50),
        Constraint::Percentage(50),
    ])
    .split(middle_layout[0]);

    
    let right_layout = Layout::vertical([
        Constraint::Percentage(50),
        Constraint::Percentage(50),
    ])
    .split(middle_layout[1]);

    
    let throttle_block = Block::default().borders(Borders::ALL).title(" THROTTLE ");
    let throttle_text = vec![
        Line::from(vec![Span::raw(format!("  Wheel Angle:    {:.1}°", state.wheel_angle_deg))]),
        Line::from(vec![Span::raw(format!("  Throttle:       {:.1}%", state.throttle_percent))]),
        Line::from(vec![]),
    ];
    let throttle_p = Paragraph::new(throttle_text).block(throttle_block);
    frame.render_widget(throttle_p, left_layout[0]);
    
    let gauge_area = Rect {
        x: left_layout[0].x + 2,
        y: left_layout[0].y + 4,
        width: left_layout[0].width.saturating_sub(4),
        height: 1,
    };
    let throttle_gauge = Gauge::default()
        .gauge_style(Style::default().fg(Color::Cyan).bg(Color::DarkGray))
        .percent(state.throttle_percent.clamp(0.0, 100.0) as u16);
    frame.render_widget(throttle_gauge, gauge_area);

    
    let xplane_block = Block::default().borders(Borders::ALL).title(" X-PLANE ");
    let xplane_text = vec![
        Line::from(vec![Span::raw(format!("  N1:             {:.1}%", state.n1_percent))]),
        Line::from(vec![Span::raw(format!("  Load:           {:.1}%", state.load_percent))]),
        Line::from(vec![Span::raw(format!("  Readback:       {:.3}", state.throttle_readback))]),
    ];
    frame.render_widget(Paragraph::new(xplane_text).block(xplane_block), left_layout[1]);

    
    let perf_block = Block::default().borders(Borders::ALL).title(" PERFORMANCE ");
    let lat_color = if state.latency_ms < 10.0 {
        Color::Green
    } else if state.latency_ms < 15.0 {
        Color::Yellow
    } else {
        Color::Red
    };
    let perf_text = vec![
        Line::from(vec![Span::raw(format!("  FPS:        {:.1}", state.fps))]),
        Line::from(vec![
            Span::raw("  Latency:    "),
            Span::styled(format!("{:.1} ms", state.latency_ms), Style::default().fg(lat_color)),
        ]),
        Line::from(vec![Span::raw(format!("  Poll Rate:  {:.0} Hz", state.input_poll_hz))]),
    ];
    frame.render_widget(Paragraph::new(perf_text).block(perf_block), right_layout[0]);

    
    let ff_block = Block::default().borders(Borders::ALL).title(" FORCE FEEDBACK ");
    let ff_text = vec![
        Line::from(vec![Span::raw(format!("  Strength:   {:.1}%", state.ff_strength))]),
        Line::from(vec![]),
    ];
    let ff_p = Paragraph::new(ff_text).block(ff_block);
    frame.render_widget(ff_p, right_layout[1]);

    let ff_gauge_area = Rect {
        x: right_layout[1].x + 2,
        y: right_layout[1].y + 3,
        width: right_layout[1].width.saturating_sub(4),
        height: 1,
    };
    let ff_gauge = Gauge::default()
        .gauge_style(Style::default().fg(Color::Magenta).bg(Color::DarkGray))
        .percent(state.ff_strength.clamp(0.0, 100.0) as u16);
    frame.render_widget(ff_gauge, ff_gauge_area);

    
    let bottom_bar = Block::default().borders(Borders::ALL);
    let bottom_text = Line::from(vec![
        Span::styled("  [C]onnect  [D]isconnect  [R]eset  [T]est Mode  [Q]uit  ", Style::default().fg(Color::White).bg(Color::DarkGray)),
    ]);
    frame.render_widget(Paragraph::new(bottom_text).block(bottom_bar), main_layout[2]);
}

pub fn handle_input(state: &mut AppState) -> bool {
    if event::poll(std::time::Duration::from_millis(0)).unwrap_or(false) {
        if let Ok(Event::Key(key)) = event::read() {
            if key.kind == KeyEventKind::Press {
                match key.code {
                    KeyCode::Char('q') | KeyCode::Char('Q') => {
                        state.should_quit = true;
                        return true;
                    }
                    KeyCode::Char('c') | KeyCode::Char('C') => {
                        state.force_connect = true;
                    }
                    KeyCode::Char('d') | KeyCode::Char('D') => {
                        state.force_disconnect = true;
                    }
                    KeyCode::Char('r') | KeyCode::Char('R') => {
                        state.force_reset = true;
                    }
                    KeyCode::Char('t') | KeyCode::Char('T') => {
                        state.test_mode = !state.test_mode;
                    }
                    _ => {}
                }
            }
        }
    }
    false
}

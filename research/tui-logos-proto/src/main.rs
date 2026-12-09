//! Prototype: agent logos in a ratatui list, in every terminal.
//!
//! `LOGOS=auto|kitty|sixel|halfblocks|text` picks the mode (default: auto,
//! which asks the terminal). `SCROLL_STEPS=n` scrolls the list `n` rows on
//! its own (to check for smearing), `EXIT_AFTER_MS` quits by itself.
//! Keys: j/k scroll, q quits.
//!
//! Not wired into the TUI: see docs/design/tui-logos.md.

use std::io;
use std::time::{Duration, Instant};

use crossterm::event::{self, Event, KeyCode};
use image::{DynamicImage, RgbaImage};
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph};
use ratatui::{DefaultTerminal, Frame};
use ratatui_image::picker::{Picker, ProtocolType};
use ratatui_image::protocol::Protocol;
use ratatui_image::{Image, Resize};

const BG: Color = Color::Rgb(26, 27, 38);

struct Agent {
    name: &'static str,
    svg: &'static [u8],
    /// Brand colour, for the glyph and the badge.
    brand: (u8, u8, u8),
    /// Nerd Font glyph when one exists (Nerd Fonts 3.4: codicons `cod-*`).
    glyph: Option<char>,
    badge: &'static str,
}

const AGENTS: [Agent; 5] = [
    Agent {
        name: "Claude Code",
        svg: include_bytes!("../../../apps/omarchy/assets/clients/claude.svg"),
        brand: (0xD9, 0x77, 0x57),
        glyph: Some('\u{EC82}'), // cod-claude
        badge: "CC",
    },
    Agent {
        name: "Codex",
        svg: include_bytes!("../../../apps/omarchy/assets/clients/codex.svg"),
        brand: (0xE6, 0xE6, 0xE6),
        glyph: Some('\u{EC81}'), // cod-openai
        badge: "CX",
    },
    Agent {
        name: "Gemini CLI",
        svg: include_bytes!("../../../apps/omarchy/assets/clients/gemini.svg"),
        brand: (0x4E, 0x8C, 0xF7),
        glyph: None,
        badge: "GE",
    },
    Agent {
        name: "GitHub Copilot",
        svg: include_bytes!("../../../apps/omarchy/assets/clients/copilot.svg"),
        brand: (0xE6, 0xE6, 0xE6),
        glyph: Some('\u{EC1E}'), // cod-copilot
        badge: "GH",
    },
    Agent {
        name: "Cursor",
        svg: include_bytes!("../../../apps/omarchy/assets/clients/cursor.svg"),
        brand: (0xE6, 0xE6, 0xE6),
        glyph: None,
        badge: "CU",
    },
];

/// SVG → RGBA at `w`×`h` pixels, logo centred, transparent background.
fn rasterize(svg: &[u8], w: u32, h: u32) -> RgbaImage {
    use resvg::tiny_skia::{Pixmap, Transform};
    let tree = resvg::usvg::Tree::from_data(svg, &Default::default()).expect("svg");
    let mut pixmap = Pixmap::new(w, h).expect("pixmap");
    let size = tree.size();
    let side = (w.min(h) as f32) * 0.9;
    let scale = side / size.width().max(size.height());
    let t = Transform::from_translate(
        (w as f32 - size.width() * scale) / 2.0,
        (h as f32 - size.height() * scale) / 2.0,
    )
    .pre_scale(scale, scale);
    resvg::render(&tree, t, &mut pixmap.as_mut());
    let rgba = pixmap
        .pixels()
        .iter()
        .flat_map(|p| {
            let c = p.demultiply();
            [c.red(), c.green(), c.blue(), c.alpha()]
        })
        .collect();
    RgbaImage::from_raw(w, h, rgba).expect("image")
}

/// One encoded logo per agent at a given cell size.
fn encode(picker: &Picker, cols: u16, rows: u16) -> (Vec<Protocol>, Duration) {
    let (fw, fh) = picker.font_size();
    let started = Instant::now();
    let protocols = AGENTS
        .iter()
        .map(|a| {
            let img = rasterize(a.svg, u32::from(fw * cols), u32::from(fh * rows));
            picker
                .new_protocol(
                    DynamicImage::ImageRgba8(img),
                    Rect::new(0, 0, cols, rows),
                    Resize::Fit(None),
                )
                .expect("protocol")
        })
        .collect();
    (protocols, started.elapsed())
}

/// A logo as quadrant blocks (2×2 pixels per cell, two colours per cell),
/// OpenTUI's "supersample" trick. Plain text: works in every terminal.
struct Quadrants {
    cols: u16,
    cells: Vec<(char, Color, Color)>,
}

impl Quadrants {
    fn new(svg: &[u8], cols: u16, rows: u16, cell: (u16, u16)) -> Self {
        const GLYPHS: [char; 16] = [
            ' ', '▘', '▝', '▀', '▖', '▌', '▞', '▛', '▗', '▚', '▐', '▜', '▄', '▙', '▟', '█',
        ];
        // Rasterise at the real pixel size (cells are about 1:2), then
        // average each half-cell × half-cell quarter into one "pixel".
        let (qw, qh) = (u32::from(cell.0.max(2)) / 2, u32::from(cell.1.max(2)) / 2);
        let big = rasterize(svg, u32::from(cols) * 2 * qw, u32::from(rows) * 2 * qh);
        let px = |x: u32, y: u32| -> [f32; 3] {
            let mut acc = [0.0f32; 3];
            for dy in 0..qh {
                for dx in 0..qw {
                    let p = big.get_pixel(x * qw + dx, y * qh + dy).0;
                    let a = f32::from(p[3]) / 255.0;
                    let bg = [26.0, 27.0, 38.0];
                    for c in 0..3 {
                        acc[c] += f32::from(p[c]) * a + bg[c] * (1.0 - a);
                    }
                }
            }
            acc.map(|v| v / (qw * qh) as f32)
        };
        let dist = |a: [f32; 3], b: [f32; 3]| (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f32>();
        let mut cells = Vec::new();
        for cy in 0..u32::from(rows) {
            for cx in 0..u32::from(cols) {
                let p = [px(cx * 2, cy * 2), px(cx * 2 + 1, cy * 2), px(cx * 2, cy * 2 + 1), px(cx * 2 + 1, cy * 2 + 1)];
                // The two most different pixels seed the two colours.
                let (mut a, mut b, mut best) = (0, 0, -1.0);
                for i in 0..4 {
                    for j in i + 1..4 {
                        if dist(p[i], p[j]) > best {
                            (a, b, best) = (i, j, dist(p[i], p[j]));
                        }
                    }
                }
                let mut bits = 0usize;
                let (mut fg, mut nf, mut bg, mut nb) = ([0.0f32; 3], 0.0, [0.0f32; 3], 0.0);
                for (i, c) in p.iter().enumerate() {
                    if dist(*c, p[a]) <= dist(*c, p[b]) {
                        bits |= 1 << i;
                        (0..3).for_each(|k| fg[k] += c[k]);
                        nf += 1.0;
                    } else {
                        (0..3).for_each(|k| bg[k] += c[k]);
                        nb += 1.0;
                    }
                }
                let rgb = |v: [f32; 3], n: f32| {
                    let n = if n == 0.0 { 1.0 } else { n };
                    Color::Rgb((v[0] / n) as u8, (v[1] / n) as u8, (v[2] / n) as u8)
                };
                let bgc = if nb == 0.0 { rgb(fg, nf) } else { rgb(bg, nb) };
                cells.push((GLYPHS[bits], rgb(fg, nf), bgc));
            }
        }
        Self { cols, cells }
    }
}

impl ratatui::widgets::Widget for &Quadrants {
    fn render(self, area: Rect, buf: &mut ratatui::buffer::Buffer) {
        for (i, (ch, fg, bg)) in self.cells.iter().enumerate() {
            let (x, y) = (area.x + i as u16 % self.cols, area.y + i as u16 / self.cols);
            if x < area.right() && y < area.bottom() {
                buf[(x, y)].set_char(*ch).set_fg(*fg).set_bg(*bg);
            }
        }
    }
}

/// `LOGOS=icy`: the integration path proposed for the TUI. The UI draws
/// the same Kitty placeholder cells it draws today (image id in the
/// foreground colour); a post-pass over the finished buffer swaps each
/// logo's first cell for its Sixel data and marks the second cell skipped.
/// The UI code does not change; only the draw call gains the post-pass.
const PLACEHOLDER: char = '\u{10EEEE}';

fn icy_encode(svg: &[u8], cell: (u16, u16)) -> String {
    let (w, h) = (u32::from(cell.0) * 2, u32::from(cell.1));
    let img = rasterize(svg, w, h);
    // Composite onto the background: no reliance on Sixel transparency.
    let rgb: Vec<u8> = img
        .pixels()
        .flat_map(|p| {
            let a = f32::from(p.0[3]) / 255.0;
            let bg = [26.0, 27.0, 38.0];
            [0, 1, 2].map(|c| (f32::from(p.0[c]) * a + bg[c] * (1.0 - a)) as u8)
        })
        .collect();
    icy_sixel::sixel_string(
        &rgb,
        w as i32,
        h as i32,
        icy_sixel::PixelFormat::RGB888,
        icy_sixel::DiffusionMethod::None,
        icy_sixel::MethodForLargest::Auto,
        icy_sixel::MethodForRep::Auto,
        icy_sixel::Quality::HIGH,
    )
    .expect("sixel")
}

fn placeholder_span(index: usize) -> Span<'static> {
    Span::styled(
        format!("{PLACEHOLDER}{PLACEHOLDER}"),
        Style::default().fg(Color::Rgb(0x53, 0x4D, index as u8 + 1)),
    )
}

fn sixel_post_pass(buf: &mut ratatui::buffer::Buffer, sixels: &[String]) {
    let area = buf.area;
    for y in area.top()..area.bottom() {
        let mut x = area.left();
        while x < area.right() {
            let cell = &buf[(x, y)];
            if cell.symbol().starts_with(PLACEHOLDER) {
                if let Color::Rgb(0x53, 0x4D, n) = cell.fg {
                    if let Some(sixel) = sixels.get(usize::from(n).wrapping_sub(1)) {
                        buf[(x, y)].set_symbol(sixel);
                        if x + 1 < area.right() {
                            buf[(x + 1, y)].set_skip(true);
                        }
                        x += 2;
                        continue;
                    }
                }
            }
            x += 1;
        }
    }
}

struct App {
    icy: Vec<String>,
    quad_small: Vec<Quadrants>,
    quad_large: Vec<Quadrants>,
    mode: String,
    picker: Option<Picker>,
    small: Vec<Protocol>,
    large: Vec<Protocol>,
    encode_time: Duration,
    scroll: usize,
}

fn main() -> io::Result<()> {
    let mode = std::env::var("LOGOS").unwrap_or_else(|_| "auto".into());
    let mut terminal = ratatui::init();
    let started = Instant::now();
    // Ask the terminal once, after entering the alternate screen and before
    // reading key events (ratatui-image's rule).
    let picker = match mode.as_str() {
        "text" | "icy" => None,
        _ => {
            let mut p = Picker::from_query_stdio().unwrap_or_else(|_| Picker::from_fontsize((8, 16)));
            p.set_background_color([26, 27, 38, 255]);
            match mode.as_str() {
                "kitty" => p.set_protocol_type(ProtocolType::Kitty),
                "sixel" => p.set_protocol_type(ProtocolType::Sixel),
                "halfblocks" => p.set_protocol_type(ProtocolType::Halfblocks),
                _ => {}
            }
            Some(p)
        }
    };
    let query_time = started.elapsed();
    let (small, large, encode_time) = match &picker {
        Some(p) => {
            let (s, t1) = encode(p, 2, 1);
            let (l, t2) = encode(p, 6, 3);
            (s, l, t1 + t2)
        }
        None => (Vec::new(), Vec::new(), Duration::ZERO),
    };
    let cell = picker.as_ref().map_or_else(
        || {
            crossterm::terminal::window_size()
                .ok()
                .filter(|s| s.width > 0 && s.columns > 0)
                .map_or((9, 20), |s| (s.width / s.columns, s.height / s.rows))
        },
        Picker::font_size,
    );
    let t = Instant::now();
    let icy: Vec<String> = if mode == "icy" { AGENTS.iter().map(|a| icy_encode(a.svg, cell)).collect() } else { Vec::new() };
    let icy_time = t.elapsed();
    let mode = match &picker {
        Some(p) => format!(
            "{mode} → {:?}, cell {:?}px, query {}ms",
            p.protocol_type(),
            p.font_size(),
            query_time.as_millis()
        ),
        None if !icy.is_empty() => format!("icy: Kitty placeholders + Sixel post-pass, cell {cell:?}px, 5 sixels in {:.1}ms", icy_time.as_secs_f64() * 1000.0),
        None => "text (no images)".into(),
    };
    let quad_small = AGENTS.iter().map(|a| Quadrants::new(a.svg, 2, 1, cell)).collect();
    let quad_large = AGENTS.iter().map(|a| Quadrants::new(a.svg, 6, 3, cell)).collect();
    let mut app = App { icy, quad_small, quad_large, mode, picker, small, large, encode_time, scroll: 0 };
    let result = run(&mut terminal, &mut app);
    ratatui::restore();
    result
}

fn run(terminal: &mut DefaultTerminal, app: &mut App) -> io::Result<()> {
    let steps: usize = std::env::var("SCROLL_STEPS").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
    let exit_after = std::env::var("EXIT_AFTER_MS").ok().and_then(|v| v.parse().ok());
    let start = Instant::now();
    let mut done = 0;
    loop {
        terminal.draw(|f| {
            draw(f, app);
            if !app.icy.is_empty() {
                sixel_post_pass(f.buffer_mut(), &app.icy);
            }
        })?;
        if exit_after.is_some_and(|ms| start.elapsed() > Duration::from_millis(ms)) {
            return Ok(());
        }
        if event::poll(Duration::from_millis(400))? {
            match event::read()? {
                Event::Key(k) => match k.code {
                    KeyCode::Char('q') | KeyCode::Esc => return Ok(()),
                    KeyCode::Char('j') | KeyCode::Down => app.scroll += 1,
                    KeyCode::Char('k') | KeyCode::Up => app.scroll = app.scroll.saturating_sub(1),
                    _ => {}
                },
                Event::Resize(..) => {}
                _ => {}
            }
        } else if done < steps && start.elapsed() > Duration::from_millis(1500) {
            app.scroll += 1;
            done += 1;
        }
    }
}

fn draw(f: &mut Frame, app: &App) {
    f.render_widget(Block::default().style(Style::default().bg(BG)), f.area());
    let [head, list, big] = Layout::vertical([
        Constraint::Length(3),
        Constraint::Length(12),
        Constraint::Min(9),
    ])
    .areas(f.area().inner(ratatui::layout::Margin::new(1, 0)));

    let dim = Style::default().fg(Color::Rgb(120, 124, 153));
    f.render_widget(
        Paragraph::new(vec![
            Line::from(Span::styled("Agent logos prototype", Style::default().add_modifier(Modifier::BOLD))),
            Line::from(Span::styled(format!("mode: {}", app.mode), dim)),
            Line::from(Span::styled(
                format!("encode 10 logos: {:.1}ms   scroll: {}   (j/k, q)", app.encode_time.as_secs_f64() * 1000.0, app.scroll),
                dim,
            )),
        ]),
        head,
    );

    // A list of 15 rows (the 5 agents three times) in a 10-row viewport,
    // scrolled by `app.scroll`: the logo of row N moves to another row.
    let block = Block::default().borders(Borders::ALL).title(" logo 2×1 │ name │ quadrants │ Nerd Font glyph │ badge ");
    let inner = block.inner(list);
    f.render_widget(block, list);
    for (i, row) in inner.rows().enumerate() {
        let index = (i + app.scroll) % 15;
        let agent = &AGENTS[index % 5];
        let [logo, name, quad, glyph, badge] = Layout::horizontal([
            Constraint::Length(3),
            Constraint::Length(20),
            Constraint::Length(12),
            Constraint::Length(16),
            Constraint::Length(5),
        ])
        .areas(row);
        if !app.icy.is_empty() {
            f.render_widget(Paragraph::new(placeholder_span(index % 5)), logo);
        } else if let Some(p) = app.small.get(index % 5) {
            f.render_widget(Image::new(p), logo);
        } else {
            // Text mode puts the glyph (or badge) where the logo goes.
            f.render_widget(Paragraph::new(text_mark(agent)), logo);
        }
        f.render_widget(Paragraph::new(format!("{} #{}", agent.name, index + 1)), name);
        f.render_widget(&app.quad_small[index % 5], quad);
        let (r, g, b) = agent.brand;
        let glyph_text = agent.glyph.map(String::from).unwrap_or_else(|| "·".into());
        f.render_widget(
            Paragraph::new(Span::styled(glyph_text, Style::default().fg(Color::Rgb(r, g, b)))),
            glyph,
        );
        f.render_widget(
            Paragraph::new(Span::styled(
                format!(" {} ", agent.badge),
                Style::default().fg(Color::Rgb(20, 20, 20)).bg(Color::Rgb(r, g, b)).add_modifier(Modifier::BOLD),
            )),
            badge,
        );
    }

    // The same logos at 6×3 cells (a header or detail view).
    let block = Block::default().borders(Borders::ALL).title(" logo 6×3 (top: image protocol, bottom: quadrants) ");
    let inner = block.inner(big);
    f.render_widget(block, big);
    let cols = Layout::horizontal([Constraint::Length(16); 5]).split(inner);
    for (i, col) in cols.iter().enumerate() {
        let [img, label, quad] = Layout::vertical([Constraint::Length(3), Constraint::Length(1), Constraint::Length(3)]).areas(*col);
        if let Some(p) = app.large.get(i) {
            f.render_widget(Image::new(p), Rect { width: 6, ..img });
        }
        f.render_widget(Paragraph::new(AGENTS[i].name), label);
        f.render_widget(&app.quad_large[i], quad);
    }
    let _ = &app.picker;
}

fn text_mark(agent: &Agent) -> Span<'static> {
    let (r, g, b) = agent.brand;
    match agent.glyph {
        Some(c) => Span::styled(String::from(c), Style::default().fg(Color::Rgb(r, g, b))),
        None => Span::styled(
            agent.badge[..1].to_string(),
            Style::default().fg(Color::Rgb(20, 20, 20)).bg(Color::Rgb(r, g, b)).add_modifier(Modifier::BOLD),
        ),
    }
}

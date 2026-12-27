//! Pieces shared by the full-screen views.
//!
//! Colors are the terminal's own, and some themes draw red as blue. So a warning is always words in
//! reverse video, never just a color.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Clear, Padding, Paragraph, Sparkline};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

pub const ACCENT: Color = Color::Cyan;
pub const DIM: Style = Style::new().add_modifier(Modifier::DIM);
pub const BOLD: Style = Style::new().add_modifier(Modifier::BOLD);
pub const WARNING: Style = Style::new()
    .add_modifier(Modifier::BOLD)
    .add_modifier(Modifier::REVERSED);
/// From this percentage on, a meter calls for attention.
const HIGH: f32 = 90.0;

/// Draws a titled box and returns the space inside.
pub fn boxed<'a>(frame: &mut Frame, area: Rect, title: impl Into<Line<'a>>) -> Rect {
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(DIM)
        .title(title)
        .title_style(Style::reset().bold())
        .padding(Padding::horizontal(1));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    inner
}

/// A box in the middle of the screen; returns the space inside.
pub fn popup(frame: &mut Frame, title: &str, width: u16, height: u16) -> Rect {
    let screen = frame.area();
    let width = width.min(screen.width);
    let height = height.min(screen.height);
    let area = Rect {
        x: (screen.width - width) / 2,
        y: (screen.height - height) / 2,
        width,
        height,
    };
    frame.render_widget(Clear, area);
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(ACCENT))
        .title(title)
        .title_style(Style::reset().bold())
        .padding(Padding::horizontal(1));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    inner
}

/// `CPU   34 %  ━━━━━━──────────────  62 °C`
pub fn meter_line(label: &str, percent: f32, detail: &str, width: u16) -> Line<'static> {
    const LABEL: usize = 9;
    const DETAIL: usize = 18;
    let label_width = label.width().max(LABEL);
    let value = if percent >= HIGH { WARNING } else { BOLD };
    let bar =
        usize::from(width).saturating_sub(label_width + 5 + 2 + 2 + detail.width().max(DETAIL));
    let mut line = Line::from(vec![
        Span::raw(format!("{label:<label_width$}")),
        Span::styled(format!("{percent:>3.0} %"), value),
        Span::raw("  "),
    ]);
    line.extend(meter(percent, bar as u16));
    line.push_span(format!("  {detail}"));
    line
}

pub fn meter(percent: f32, width: u16) -> Vec<Span<'static>> {
    let full = (percent.clamp(0.0, 100.0) / 100.0 * f32::from(width)).round() as usize;
    vec![
        Span::styled("━".repeat(full), Style::new().fg(ACCENT)),
        Span::styled("─".repeat(usize::from(width) - full), DIM),
    ]
}

/// The last values as bars, with the newest at the right. Without data there is a gap.
pub fn chart(
    frame: &mut Frame,
    area: Rect,
    values: impl DoubleEndedIterator<Item = Option<u64>>,
    max: u64,
) {
    let width = usize::from(area.width);
    let mut recent: Vec<_> = values.rev().take(width).collect();
    recent.resize(width, None);
    recent.reverse();
    frame.render_widget(
        Sparkline::default()
            .data(recent)
            .max(max.max(1))
            .style(Style::new().fg(ACCENT)),
        area,
    );
}

/// One text at each end of the line. The right one gives way if they do not fit.
pub fn ends<'a>(left: impl Into<Line<'a>>, right: impl Into<Line<'a>>, width: u16) -> Line<'a> {
    let (mut line, right) = (left.into(), right.into());
    let used = line.width() + right.width();
    if used < usize::from(width) {
        line.push_span(" ".repeat(usize::from(width) - used));
        line.extend(right);
    }
    line
}

pub fn shorten(text: &str, width: usize) -> String {
    if text.width() <= width {
        return text.to_owned();
    }
    let mut short = String::new();
    let mut used = 1;
    for letter in text.chars() {
        used += letter.width().unwrap_or(0);
        if used > width {
            break;
        }
        short.push(letter);
    }
    if width > 0 {
        short.push('…');
    }
    short
}

/// Pads with spaces up to a width, counting columns and not letters.
pub fn pad(text: &str, width: usize) -> String {
    let text = shorten(text, width);
    let gap = width - text.width();
    text + &" ".repeat(gap)
}

/// Digits five pixels high. A pixel is two columns wide, so it looks square.
pub fn big(text: &str, scale: u16, style: Style) -> Vec<Line<'static>> {
    let scale = usize::from(scale);
    let mut lines = Vec::new();
    for row in 0..5 {
        let mut line = String::new();
        for letter in text.chars() {
            for pixel in glyph(letter)[row].chars() {
                let cell = if pixel == '#' { '█' } else { ' ' };
                line.extend(std::iter::repeat_n(cell, 2 * scale));
            }
            line.extend(std::iter::repeat_n(' ', 2 * scale));
        }
        for _ in 0..scale {
            lines.push(Line::styled(line.clone(), style));
        }
    }
    lines
}

fn glyph(letter: char) -> [&'static str; 5] {
    match letter {
        '0' => ["###", "# #", "# #", "# #", "###"],
        '1' => ["## ", " # ", " # ", " # ", "###"],
        '2' => ["###", "  #", "###", "#  ", "###"],
        '3' => ["###", "  #", "###", "  #", "###"],
        '4' => ["# #", "# #", "###", "  #", "  #"],
        '5' => ["###", "#  ", "###", "  #", "###"],
        '6' => ["###", "#  ", "###", "# #", "###"],
        '7' => ["###", "  #", "  #", "  #", "  #"],
        '8' => ["###", "# #", "###", "# #", "###"],
        '9' => ["###", "# #", "###", "  #", "###"],
        ':' => [" ", "#", " ", "#", " "],
        _ => [" "; 5],
    }
}

/// Draws lines from the top, cutting what does not fit.
pub fn lines(frame: &mut Frame, area: Rect, lines: Vec<Line<'_>>) {
    frame.render_widget(Paragraph::new(lines), area);
}

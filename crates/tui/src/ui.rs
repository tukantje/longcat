use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, List, ListItem, Paragraph},
    Frame,
};
use crate::app::{App, CurrentScreen};
use longcat_core::{MoveType, Post, PostType};

const COLOR_BG: Color = Color::Rgb(15, 15, 25);         // Very dark blue-gray
const COLOR_BORDER: Color = Color::Rgb(80, 60, 120);    // Muted purple
const COLOR_ACCENT: Color = Color::Rgb(255, 0, 150);    // Neon Pink
const COLOR_HIGHLIGHT: Color = Color::Rgb(0, 255, 200); // Electric Cyan
const COLOR_TEXT: Color = Color::Rgb(230, 230, 240);    // Off-white
const COLOR_DIM: Color = Color::Rgb(100, 100, 120);     // Dim gray-blue

// Helper for linear interpolation of colors
fn lerp_color(start: Color, end: Color, t: f32) -> Color {
    if let (Color::Rgb(r1, g1, b1), Color::Rgb(r2, g2, b2)) = (start, end) {
        let r = (r1 as f32 + (r2 as f32 - r1 as f32) * t) as u8;
        let g = (g1 as f32 + (g2 as f32 - g1 as f32) * t) as u8;
        let b = (b1 as f32 + (b2 as f32 - b1 as f32) * t) as u8;
        Color::Rgb(r, g, b)
    } else {
        start
    }
}

pub fn draw(f: &mut Frame, app: &mut App) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3), // Header
            Constraint::Min(0),    // Content
            Constraint::Length(3), // Footer
        ])
        .split(f.area());

    // render a background block to set the theme tone
    f.render_widget(Block::default().style(Style::default().bg(COLOR_BG)), f.area());

    draw_header(f, app, chunks[0]);
    draw_main_layout(f, app, chunks[1]);
    draw_footer(f, app, chunks[2]);
}

fn draw_header(f: &mut Frame, _app: &App, area: Rect) {
    // Gradient text generation
    let text = "LONGCAT // NEURAL LINK V2.0";
    let len = text.len();
    let mut spans = Vec::new();
    
    for (i, c) in text.chars().enumerate() {
        let t = i as f32 / len as f32;
        let color = lerp_color(COLOR_ACCENT, COLOR_HIGHLIGHT, t);
        spans.push(Span::styled(c.to_string(), Style::default().fg(color).add_modifier(Modifier::BOLD)));
    }

    let title = Paragraph::new(Line::from(spans))
        .alignment(ratatui::layout::Alignment::Center)
        .block(Block::default()
            .borders(Borders::BOTTOM)
            .border_style(Style::default().fg(COLOR_BORDER)));
    
    f.render_widget(title, area);
}

pub fn draw_main_layout(f: &mut Frame, app: &mut App, area: Rect) {
    let global_layout = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage(20), // Sidebar
            Constraint::Percentage(80), // Main Content
        ])
        .split(area);

    // Draw Sidebar
    draw_sidebar(f, app, global_layout[0]);
    
    // Draw Main Content
    match &mut app.current_screen {
        CurrentScreen::Home => {
             // Home is now just "Empty Main". Sidebar is always visible.
             // Maybe render a "Welcome" or "Select an Article" message in main area?
             let block = Block::default()
                 .borders(Borders::ALL)
                 .border_style(Style::default().fg(COLOR_DIM))
                 .title(" Welcome to Longcat ");
             let text = Paragraph::new(vec![
                 Line::from("Select an article from the sidebar to begin reading."),
                 Line::from(" "),
                 Line::from("Press 'n' to draft a new article."),
                 Line::from("Press 'g' to view the Semantic Graph."),
             ])
             .style(Style::default().fg(COLOR_TEXT))
             .block(block)
             .alignment(ratatui::layout::Alignment::Center);
             f.render_widget(text, global_layout[1]);
        },
        CurrentScreen::Reading(state) => {
            draw_content(f, state, global_layout[1]);
        },
        CurrentScreen::Writing(state) => {
            draw_writing_split(f, &mut app.textarea, state, global_layout[1]);
        },
        CurrentScreen::Graph(state) => {
            draw_graph(f, state, global_layout[1]);
        }
    }
    
    // The footer is handled by the main `draw` function, not here.
    // The `global_layout` here refers to the entire frame, but `draw_main_layout`
    // is called with `chunks[1]` (the content area) from the main `draw` function.
    // This means `f.size()` inside `draw_main_layout` is actually the `chunks[1]` area.
    // The comment about `draw_footer(f, app, f.size());` is a remnant of a different layout structure.
    // The current structure correctly places header, main_layout (which includes sidebar and content), and footer.
}

fn draw_graph(f: &mut Frame, state: &mut crate::app::GraphState, area: Rect) {
    let items: Vec<ListItem> = state.flattened_nodes
        .iter()
        .map(|node| {
            let symbol = match node.post.move_type {
                MoveType::Challenge => "⚡",
                MoveType::Support => "▲",
                MoveType::Question => "?",
                MoveType::Extend => "+",
                _ => "•",
            };
            
            let color = match node.post.move_type {
                MoveType::Challenge => Color::Red, // Challenge = Red
                MoveType::Support => Color::Green, // Support = Green
                MoveType::Question => Color::Yellow, // Question = Yellow
                MoveType::Extend => Color::Blue,   // Extend = Blue
                _ => COLOR_TEXT,
            };

            ListItem::new(Line::from(vec![
                Span::styled(format!("{}{}", node.prefix, symbol), Style::default().fg(color)),
                Span::styled(format!(" {}", node.post.title), Style::default().fg(if node.depth == 0 { COLOR_ACCENT } else { COLOR_TEXT })),
            ]))
        })
        .collect();

    let list = List::new(items)
        .block(Block::default()
            .borders(Borders::ALL)
            .title(" SEMANTIC GRAPH ")
            .border_style(Style::default().fg(COLOR_BORDER)))
        .highlight_style(Style::default().bg(Color::Rgb(40, 40, 60)).add_modifier(Modifier::BOLD))
        .highlight_symbol(">> ");

    f.render_stateful_widget(list, area, &mut state.list_state);
}

fn draw_sidebar(f: &mut Frame, app: &mut App, area: Rect) {
    let focus_color = if app.focus == crate::app::AppFocus::Sidebar { COLOR_HIGHLIGHT } else { COLOR_DIM };
    
    let items: Vec<ListItem> = app.posts
        .iter()
        .map(|post| {
             let icon = match post.post_type {
                 PostType::Article => "📄",
                 PostType::Move => "⤷", 
             };
             
             ListItem::new(Line::from(vec![
                 Span::styled(format!("{} ", icon), Style::default().fg(COLOR_DIM)),
                 Span::raw(post.title.clone()),
             ]))
        })
        .collect();

    let list = List::new(items)
        .block(Block::default()
            .borders(Borders::ALL)
            .title(" LIBRARY ")
            .border_style(Style::default().fg(focus_color)))
        .highlight_style(Style::default().bg(Color::Rgb(40, 40, 50)).add_modifier(Modifier::BOLD))
        .highlight_symbol("> ");

    f.render_stateful_widget(list, area, &mut app.list_state);
}



// Updated signature: pass App and ReadingState
// In app.rs, App::new
// Fix draw_content to NOT take &App, because we already borrow state mutable from it.
// We only needed App for "Pulse" rendering? No, pulse is in state.
// We needed App for... nothing? `draw_pulse` takes replies (from state) and list state (from state).
// Ah, `draw_content` was taking `_app`. We can just remove it.

fn draw_content(f: &mut Frame, state: &mut crate::app::ReadingState, area: Rect) {
    let layout = Layout::default()
       .direction(Direction::Horizontal)
       .constraints([
           Constraint::Percentage(70),
           Constraint::Percentage(30),
       ])
       .split(area);

    let (article_border, pulse_border) = match state.focused_pane {
        crate::app::ReadingPane::Article => (COLOR_HIGHLIGHT, COLOR_DIM),
        crate::app::ReadingPane::Pulse => (COLOR_DIM, COLOR_HIGHLIGHT),
    };
    
    let is_focused = state.focused_pane == crate::app::ReadingPane::Article;
    render_article(f, state, layout[0], article_border, is_focused);
    
    draw_pulse(f, &state.content.replies, layout[1], pulse_border, &mut state.pulse_list_state);
}

fn render_article(f: &mut Frame, state: &crate::app::ReadingState, area: Rect, border_color: Color, is_focused: bool) {
    // Render Paragraph with styling manually
    let mut styled_lines = Vec::new();
    for (i, line_str) in state.lines.iter().enumerate() {
        let mut style = Style::default();
        
        // Apply Visual Selection Highlight
        if let Some(start_row) = state.selection_start {
            let start = start_row.min(state.cursor_row);
            let end = start_row.max(state.cursor_row);
            if i >= start && i <= end {
                style = style.bg(Color::Rgb(60, 50, 80));
            }
        }
        
        // Apply Cursor Highlight
        if i == state.cursor_row {
            if is_focused {
                style = style.fg(Color::Black).bg(COLOR_ACCENT); // Inverted cursor
            } else {
                style = style.bg(Color::DarkGray); // Passive cursor
            }
        }
        
        styled_lines.push(Line::from(Span::styled(line_str, style)));
    }
    
    // We create the paragraph from styled lines
    let paragraph = Paragraph::new(styled_lines)
        .block(Block::default()
            .borders(Borders::ALL)
            .title(format!(" DATALINK :: {} ", state.content.metadata.title))
            .title_style(Style::default().fg(COLOR_ACCENT))
            .border_style(Style::default().fg(border_color)))
        .scroll((state.scroll_offset, 0));

    f.render_widget(paragraph, area);
}

fn draw_writing_split(f: &mut Frame, textarea: &mut tui_textarea::TextArea<'static>, state: &mut crate::app::WritingState, area: Rect) {
    // Determine layout: Split if reading_state exists, else full
    if let Some(ref mut read_state) = state.reading_state {
        let layout = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Percentage(60), // Article
                Constraint::Percentage(40), // Editor
            ])
            .split(area);
            
        let (article_border, editor_border) = match state.focus {
            crate::app::WritingFocus::Article => (COLOR_HIGHLIGHT, COLOR_DIM),
            crate::app::WritingFocus::Editor => (COLOR_DIM, COLOR_HIGHLIGHT),
        };
        
        // Render Article
        render_article(f, read_state, layout[0], article_border, state.focus == crate::app::WritingFocus::Article);
        
        // Render Editor
        // We need to update block style of textarea based on focus
        textarea.set_block(Block::default()
            .borders(Borders::ALL)
            .title(" Post Editor [Write Mode] ")
            .border_style(Style::default().fg(editor_border)));
        f.render_widget(&*textarea, layout[1]);
        
    } else {
        // Full Editor
        textarea.set_block(Block::default()
            .borders(Borders::ALL)
            .title(" Post Editor [Write Mode] ")
            .border_style(Style::default().fg(COLOR_HIGHLIGHT)));
        f.render_widget(&*textarea, area);
    }
}

fn draw_pulse(f: &mut Frame, replies: &[Post], area: Rect, border_color: Color, list_state: &mut ratatui::widgets::ListState) {
    let items: Vec<ListItem> = replies
        .iter()
        .map(|r| {
             let move_type = r.move_type.clone();
             let symbol = match move_type {
                 MoveType::Challenge => "⚡",
                 MoveType::Support => "▲",
                 MoveType::Question => "?",
                 MoveType::Extend => "+",
                 _ => "o",
             };
             ListItem::new(Line::from(vec![
                 Span::styled(format!("{} ", symbol), Style::default().fg(COLOR_ACCENT)),
                 Span::raw(r.title.clone()),
             ]))
        })
        .collect();

    let items = if items.is_empty() {
        vec![ListItem::new(Span::styled("No incoming signals...", Style::default().fg(COLOR_DIM).add_modifier(Modifier::ITALIC)))]
    } else {
        items
    };

    let list = List::new(items)
        .block(Block::default()
            .borders(Borders::ALL)
            .title(" THE PULSE ")
            .title_style(Style::default().fg(Color::Cyan))
            .border_style(Style::default().fg(border_color)))
        .highlight_style(Style::default().bg(Color::Rgb(40, 30, 60)).fg(COLOR_HIGHLIGHT).add_modifier(Modifier::BOLD))
        .highlight_symbol(">> ");
            
    f.render_stateful_widget(list, area, list_state);
}

fn draw_footer(f: &mut Frame, app: &App, area: Rect) {
    let msg = match &app.current_screen {
        CurrentScreen::Home => "NAV: j/k | READ: Enter | WRITE: n | DRAFT: d | QUIT: q".to_string(),
        CurrentScreen::Reading(state) => {
            let vis = if let Some(start_row) = state.selection_start {
                let end_row = state.cursor_row;
                let count = (start_row.max(end_row) - start_row.min(end_row)) + 1;
                format!("[VISUAL: {} lines] ", count)
            } else { 
                "".to_string() 
            };
            format!("{}BACK: Esc | FORK: f | REPLY: r | VISUAL: v | QUIT: q", vis)
        },
        CurrentScreen::Writing(state) => {
            let base = "PUBLISH: Ctrl+p | TYPE: Ctrl+t | CANCEL: Esc";
            if state.reading_state.is_some() {
                 format!("{} | SWITCH: Tab | QUOTE: Enter", base)
            } else {
                 base.to_string()
            }
        },
        CurrentScreen::Graph(_) => "NAV: j/k | READ: Enter | BACK: Esc".to_string(),
    };

    let info = Paragraph::new(msg)
        .style(Style::default().fg(COLOR_DIM))
        .alignment(ratatui::layout::Alignment::Center)
        .block(Block::default()
            .borders(Borders::TOP)
            .border_style(Style::default().fg(COLOR_BORDER)));
    f.render_widget(info, area);
}

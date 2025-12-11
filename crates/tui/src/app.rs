use anyhow::Result;
use ratatui::crossterm::event::{self, Event, KeyCode, MouseEvent, MouseEventKind, KeyEvent};
use ratatui::widgets::{Block, Borders, ListState};
use tui_textarea::TextArea;
use tracing;
use uuid::Uuid;
use reqwest::Client; // Import Client

use crate::api::ApiClient;
use longcat_core::{Post, PostContent, MoveType, PostType, CreatePostRequest};

#[derive(Debug, Clone, PartialEq)] // Added PartialEq for UI checks
pub enum ReadingPane {
    Article,
    Pulse,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ReadingState {
    pub content: PostContent,
    pub focused_pane: ReadingPane,
    pub pulse_list_state: ListState,
    pub lines: Vec<String>,
    pub cursor_row: usize,
    pub scroll_offset: u16,
    pub selection_start: Option<usize>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum WritingFocus {
    Article,
    Editor,
}

pub struct WritingState {
    pub reading_state: Option<ReadingState>,
    pub focus: WritingFocus,
}

#[derive(Clone, Debug)]
pub struct GraphNode {
    pub post: Post,
    pub depth: usize,
    pub prefix: String, 
}

pub struct GraphState {
    pub flattened_nodes: Vec<GraphNode>,
    pub list_state: ListState,
}

pub enum CurrentScreen {
    Home,
    Reading(ReadingState),
    Writing(WritingState),
    Graph(GraphState),
}

#[derive(Debug, Clone, PartialEq)]
pub enum AppFocus {
    Sidebar,
    Main,
}

pub struct App {
    pub api_client: ApiClient,
    pub current_screen: CurrentScreen,
    pub focus: AppFocus,
    pub textarea: TextArea<'static>,
    pub posts: Vec<Post>,
    
    // Draft state
    pub draft_parent_id: Option<Uuid>,
    pub draft_move_type: MoveType,
    pub draft_post_type: PostType,

    // Navigation state
    pub list_state: ListState,
    pub pending_navigation: Option<Uuid>,
    pub history: Vec<Uuid>,
    
    // UI state
    pub terminal_size: (u16, u16),
}

impl App {
    pub fn new() -> App {
        let client = ApiClient::new("http://localhost:3000".to_string());
        
        let mut textarea = TextArea::default();
        textarea.set_block(Block::default().borders(Borders::ALL).title(" Post Editor "));

        App {
            api_client: client,
            current_screen: CurrentScreen::Home,
            focus: AppFocus::Sidebar,
            textarea,
            posts: Vec::new(),
            draft_parent_id: None,
            draft_move_type: MoveType::None,
            draft_post_type: PostType::Article,
            list_state: ListState::default(),
            pending_navigation: None,
            history: Vec::new(),
            terminal_size: (0, 0),
        }
    }

    pub async fn init(&mut self) {
         self.load_posts().await;
    }

    pub async fn load_graph(&mut self) {
        if let Ok(posts) = self.api_client.fetch_posts().await {
            // Build adjacency list
            let mut children_map: std::collections::HashMap<Option<Uuid>, Vec<Post>> = std::collections::HashMap::new();
            for post in &posts {
                children_map.entry(post.parent_id).or_default().push(post.clone());
            }
            
            // Sort children by date (oldest first? or newest?)
            // Let's do oldest first for chronological flow
            for children in children_map.values_mut() {
                children.sort_by_key(|p| p.created_at);
            }
            
            let mut flattened = Vec::new();
            
            // Start with roots (parent_id is None)
            if let Some(roots) = children_map.get(&None) {
                for root in roots {
                    self.traverse_graph(root, &children_map, 0, "", "", &mut flattened);
                }
            }
            
            let mut state = GraphState {
                flattened_nodes: flattened,
                list_state: ListState::default(),
            };
            if !state.flattened_nodes.is_empty() {
                state.list_state.select(Some(0));
            }
            
            self.current_screen = CurrentScreen::Graph(state);
        }
    }
    
    fn traverse_graph(&self, current: &Post, map: &std::collections::HashMap<Option<Uuid>, Vec<Post>>, depth: usize, indent: &str, connector: &str, out: &mut Vec<GraphNode>) {
        let prefix = format!("{}{}", indent, connector);
        // Special case for root: if depth 0, maybe no connector?
        // But if we passed "", "" for root, prefix is "". Correct.
        
        let node = GraphNode {
            post: current.clone(),
            depth,
            prefix,
        };
        out.push(node);
        
        let next_indent = if depth > 0 {
            if connector == "└─ " {
                format!("{}   ", indent)
            } else {
                format!("{}│  ", indent)
            }
        } else {
            "".to_string()
        };

        if let Some(children) = map.get(&Some(current.id)) {
            let count = children.len();
            for (i, child) in children.iter().enumerate() {
                let is_last = i == count - 1;
                let child_connector = if is_last { "└─ " } else { "├─ " };
                self.traverse_graph(child, map, depth + 1, &next_indent, child_connector, out);
            }
        }
    }

    pub async fn load_posts(&mut self) {
        match self.api_client.fetch_posts().await {
            Ok(mut posts) => {
                posts.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
                self.posts = posts;
                if !self.posts.is_empty() {
                    self.list_state.select(Some(0));
                }
            }
            Err(e) => {
                tracing::error!("Failed to fetch posts: {}", e);
            }
        }
    }

    pub fn next(&mut self) {
        let i = match self.list_state.selected() {
            Some(i) => {
                if i >= self.posts.len() - 1 {
                    0
                } else {
                    i + 1
                }
            }
            None => 0,
        };
        self.list_state.select(Some(i));
    }

    pub fn previous(&mut self) {
        let i = match self.list_state.selected() {
            Some(i) => {
                if i == 0 {
                    self.posts.len() - 1
                } else {
                    i - 1
                }
            }
            None => 0,
        };
        self.list_state.select(Some(i));
    }

    pub async fn select_current(&mut self) {
        if let Some(i) = self.list_state.selected() {
            if let Some(post) = self.posts.get(i) {
                // Use the shared navigation logic
                self.navigate_to_post(post.id).await;
            }
        }
    }

    pub async fn publish_post(&mut self) {
        let lines = self.textarea.lines();
        if lines.len() < 1 { return; } // Empty
        
        let title = lines[0].clone();
        let content = lines[1..].join("\n");
        
        // Determine PostType
        let post_type = self.draft_post_type.clone();
        
        // Safety check: if parenting, default to Move if Article not set? 
        // No, let explicit user choice rule. But if new post (Home -> n), it should be Article.
        // I need to ensure 'n' sets it to Article.

        let req = CreatePostRequest {
            title,
            content,
            author_id: Uuid::parse_str("00000000-0000-0000-0000-000000000000").unwrap_or_default(),
            post_type: post_type.clone(),
            move_type: self.draft_move_type,
            parent_id: self.draft_parent_id,
        };

        tracing::info!("Publishing post: type={:?}, move={:?}, parent={:?}", post_type, self.draft_move_type, self.draft_parent_id);

        match self.api_client.create_post(req).await {
            Ok(_) => {
                self.load_posts().await;
                self.current_screen = CurrentScreen::Home;
                // Clear textarea and draft state
                self.textarea = TextArea::default();
                self.draft_parent_id = None;
                self.draft_move_type = MoveType::None;
            }
            Err(e) => tracing::error!("Failed to create post: {}", e),
        }
    }

    pub async fn handle_key(&mut self, key: ratatui::crossterm::event::KeyEvent) -> bool {
        if key.kind == ratatui::crossterm::event::KeyEventKind::Press {
            // Global Hotkeys for Focus Switching
            match key.code {
                ratatui::crossterm::event::KeyCode::Left | ratatui::crossterm::event::KeyCode::Char('h') if key.modifiers.contains(ratatui::crossterm::event::KeyModifiers::CONTROL) => {
                    self.focus = AppFocus::Sidebar;
                    return false;
                },
                ratatui::crossterm::event::KeyCode::Right | ratatui::crossterm::event::KeyCode::Char('l') if key.modifiers.contains(ratatui::crossterm::event::KeyModifiers::CONTROL) => {
                    self.focus = AppFocus::Main;
                    return false;
                },
                ratatui::crossterm::event::KeyCode::Char('q') if key.modifiers.contains(ratatui::crossterm::event::KeyModifiers::CONTROL) => {
                    let is_at_home = matches!(self.current_screen, CurrentScreen::Home);
                    if !self.history.is_empty() || !is_at_home {
                        self.reset_to_home();
                        return false;
                    } else {
                        return true;
                    }
                },
                _ => {}
            }

            // Pending State Transitions (to avoid borrow checker issues)
            // (TextArea, draft_parent_id, draft_move_type, draft_post_type, WritingState)
            let mut transition_to_writing: Option<(TextArea<'static>, Option<Uuid>, MoveType, PostType, WritingState)> = None;
            // Flag to handle state transitions outside of borrow scope if needed
            // let mut switch_to_home = false; // logic moved to history
            let mut switch_to_graph = false;
            let mut should_go_back = false;
            let mut should_publish = false;

            // Route input based on focus
            match self.focus {
                AppFocus::Sidebar => {
                    match key.code {
                        ratatui::crossterm::event::KeyCode::Down | ratatui::crossterm::event::KeyCode::Char('j') => self.next(),
                        ratatui::crossterm::event::KeyCode::Up | ratatui::crossterm::event::KeyCode::Char('k') => self.previous(),
                        ratatui::crossterm::event::KeyCode::Char('r') => self.load_posts().await,
                        ratatui::crossterm::event::KeyCode::Enter => {
                            self.select_current().await;
                        },
                        ratatui::crossterm::event::KeyCode::Char('n') => {
                            let mut textarea = TextArea::default();
                            textarea.set_block(Block::default().borders(Borders::ALL).title(" Post Editor "));
                            transition_to_writing = Some((
                                textarea, 
                                None, 
                                MoveType::None, 
                                PostType::Article, 
                                WritingState { reading_state: None, focus: WritingFocus::Editor }
                            ));
                        },
                        ratatui::crossterm::event::KeyCode::Char('g') => {
                             switch_to_graph = true;
                        },
                        ratatui::crossterm::event::KeyCode::Right | ratatui::crossterm::event::KeyCode::Char('l') => {
                             self.focus = AppFocus::Main;
                        },
                        _ => {}
                    }
                },
                AppFocus::Main => {
                    match &mut self.current_screen {
                        CurrentScreen::Home => {
                            match key.code {
                                ratatui::crossterm::event::KeyCode::Left | ratatui::crossterm::event::KeyCode::Char('h') => {
                                    self.focus = AppFocus::Sidebar;
                                },
                                ratatui::crossterm::event::KeyCode::Char('n') => {
                                    let mut textarea = TextArea::default();
                                    textarea.set_block(Block::default().borders(Borders::ALL).title(" Post Editor "));
                                    transition_to_writing = Some((
                                        textarea, 
                                        None, 
                                        MoveType::None, 
                                        PostType::Article, 
                                        WritingState { reading_state: None, focus: WritingFocus::Editor }
                                    ));
                                },
                                ratatui::crossterm::event::KeyCode::Char('g') => {
                                    switch_to_graph = true;
                                },
                                ratatui::crossterm::event::KeyCode::Enter => {
                                    self.select_current().await;
                                },
                                ratatui::crossterm::event::KeyCode::Char('d') => {
                                    // Resume Draft if possible, else new?
                                    // Simplified: Treat as new for now or resume existing fields?
                                    // Ideally we check self.textarea content. 
                                    // For now, let's just switch to Writing with existing state.
                                    let ws = WritingState { reading_state: None, focus: WritingFocus::Editor };
                                    // We need to NOT overwrite textarea if we are resuming. 
                                    // Special case: we can just switch screen directly here?
                                    // But we need to update current_screen.
                                    // Let's use transition but with current textarea (cloned? No expensive).
                                    // We can't move out of self.textarea while borrowing self.
                                    // Workaround: Use a flag "EnableWriting" without data?
                                    // Or just:
                                },
                                ratatui::crossterm::event::KeyCode::Char('q') => {
                                    return true;
                                },
                                _ => {}
                             }
                             
                             if key.code == ratatui::crossterm::event::KeyCode::Char('d') {
                                 // Handle resume here to avoid borrow issues
                                 // We just set current screen to writing.
                                 // But we need to set it AFTER match. 
                                 // Let's use a separate flag?
                                 // Actually, we can assign to transition_to_writing with CURRENT values?
                                 // No, we can't read current values easily.
                                 // Hack: just set transition with empty/dummy and handle "Resume" logic specially?
                                 // Better: separate flag `resume_writing`.
                             }
                        },
                        CurrentScreen::Graph(ref mut state) => {
                            match key.code {
                                ratatui::crossterm::event::KeyCode::Left | ratatui::crossterm::event::KeyCode::Char('h') => {
                                    self.focus = AppFocus::Sidebar;
                                },
                                ratatui::crossterm::event::KeyCode::Esc => {
                                    should_go_back = true;
                                },
                                ratatui::crossterm::event::KeyCode::Down | ratatui::crossterm::event::KeyCode::Char('j') => {
                                    if !state.flattened_nodes.is_empty() {
                                        let i = match state.list_state.selected() {
                                            Some(i) => if i >= state.flattened_nodes.len() - 1 { 0 } else { i + 1 },
                                            None => 0,
                                        };
                                        state.list_state.select(Some(i));
                                    }
                                },
                                ratatui::crossterm::event::KeyCode::Up | ratatui::crossterm::event::KeyCode::Char('k') => {
                                    if !state.flattened_nodes.is_empty() {
                                        let i = match state.list_state.selected() {
                                            Some(i) => if i == 0 { state.flattened_nodes.len() - 1 } else { i - 1 },
                                            None => 0,
                                        };
                                        state.list_state.select(Some(i));
                                    }
                                },
                                ratatui::crossterm::event::KeyCode::Enter => {
                                    if let Some(i) = state.list_state.selected() {
                                        if let Some(node) = state.flattened_nodes.get(i) {
                                            let id = node.post.id;
                                            self.pending_navigation = Some(id);
                                        }
                                    }
                                },
                                _ => {}
                            }
                        },
                        CurrentScreen::Reading(ref mut state) => {
                             match state.focused_pane {
                                 ReadingPane::Article => {
                                      match key.code {
                                          ratatui::crossterm::event::KeyCode::Down | ratatui::crossterm::event::KeyCode::Char('j') => {
                                             if !state.lines.is_empty() && state.cursor_row < state.lines.len() - 1 {
                                                  state.cursor_row += 1;
                                                  // Auto-scroll
                                                  if state.cursor_row > state.scroll_offset as usize + 15 {
                                                      state.scroll_offset += 1;
                                                  }
                                             }
                                          },
                                          ratatui::crossterm::event::KeyCode::Up | ratatui::crossterm::event::KeyCode::Char('k') => {
                                             if state.cursor_row > 0 {
                                                  state.cursor_row -= 1;
                                                  if state.cursor_row < state.scroll_offset as usize {
                                                      state.scroll_offset = state.scroll_offset.saturating_sub(1);
                                                  }
                                             }
                                          },
                                          ratatui::crossterm::event::KeyCode::Left | ratatui::crossterm::event::KeyCode::Char('h') => {
                                              self.focus = AppFocus::Sidebar;
                                          },
                                          ratatui::crossterm::event::KeyCode::Right | ratatui::crossterm::event::KeyCode::Char('l') => {
                                              state.focused_pane = ReadingPane::Pulse;
                                          },
                                          ratatui::crossterm::event::KeyCode::Tab => {
                                              state.focused_pane = ReadingPane::Pulse;
                                          },
                                          ratatui::crossterm::event::KeyCode::Esc => {
                                              should_go_back = true;
                                          },
                                          ratatui::crossterm::event::KeyCode::Char('v') => {
                                              if state.selection_start.is_some() {
                                                  state.selection_start = None;
                                              } else {
                                                  state.selection_start = Some(state.cursor_row);
                                              }
                                          },
                                          _ => {}
                                      }
                                 },
                                 ReadingPane::Pulse => {
                                      match key.code {
                                          ratatui::crossterm::event::KeyCode::Down | ratatui::crossterm::event::KeyCode::Char('j') => {
                                               if !state.content.replies.is_empty() {
                                                   let i = match state.pulse_list_state.selected() {
                                                       Some(i) => if i >= state.content.replies.len() - 1 { 0 } else { i + 1 },
                                                       None => 0,
                                                   };
                                                   state.pulse_list_state.select(Some(i));
                                               }
                                          },
                                          ratatui::crossterm::event::KeyCode::Up | ratatui::crossterm::event::KeyCode::Char('k') => {
                                               if !state.content.replies.is_empty() {
                                                   let i = match state.pulse_list_state.selected() {
                                                       Some(i) => if i == 0 { state.content.replies.len() - 1 } else { i - 1 },
                                                       None => 0,
                                                   };
                                                   state.pulse_list_state.select(Some(i));
                                               }
                                          },
                                          ratatui::crossterm::event::KeyCode::Left | ratatui::crossterm::event::KeyCode::Char('h') => {
                                              state.focused_pane = ReadingPane::Article;
                                          },
                                          ratatui::crossterm::event::KeyCode::Tab => {
                                              state.focused_pane = ReadingPane::Article;
                                          },
                                          ratatui::crossterm::event::KeyCode::Esc => {
                                              should_go_back = true;
                                          },
                                          ratatui::crossterm::event::KeyCode::Enter => {
                                               // Open reply
                                               if let Some(i) = state.pulse_list_state.selected() {
                                                   if let Some(reply) = state.content.replies.get(i) {
                                                       // We need to trigger navigation. 
                                                       // Can't call navigate_to_post here due to borrow.
                                                       self.pending_navigation = Some(reply.id);
                                                   }
                                               }
                                          },
                                          _ => {}
                                      }
                                 }
                             }
                             
                             // Global Reading Keys (Fork/Reply)
                             match key.code {
                                 ratatui::crossterm::event::KeyCode::Char('f') => {
                                      // Fork
                                      let parent_id = state.content.metadata.id;
                                      let parent_title = state.content.metadata.title.clone();
                                      let current_row = state.cursor_row;
                                      let selected_lines = if let Some(start_row) = state.selection_start {
                                           let start = start_row.min(current_row);
                                           let end = start_row.max(current_row);
                                           state.lines.iter().enumerate().filter(|(i, _)| *i >= start && *i <= end).map(|(_, l)| l.clone()).collect()
                                      } else {
                                           state.lines.get(current_row).map(|l| vec![l.clone()]).unwrap_or_default()
                                      };
                                      state.selection_start = None; // Reset selection in UI
                                      
                                      let mut lines = vec![format!("FORK: {}", parent_title), "".to_string()];
                                      for line in selected_lines { lines.push(format!("> {}", line)); }
                                      lines.push("".to_string());
                                      
                                      let mut ta = TextArea::new(lines);
                                      ta.move_cursor(tui_textarea::CursorMove::Bottom);
                                      
                                      transition_to_writing = Some((
                                          ta,
                                          Some(parent_id),
                                          MoveType::Challenge,
                                          PostType::Article,
                                          WritingState { reading_state: Some((*state).clone()), focus: WritingFocus::Editor }
                                      ));
                                 },
                                 ratatui::crossterm::event::KeyCode::Char('r') => {
                                      // Reply
                                      let parent_id = state.content.metadata.id;
                                      let parent_slug = state.content.metadata.slug.clone();
                                      let current_row = state.cursor_row;
                                      let selected_lines = if let Some(start_row) = state.selection_start {
                                           let start = start_row.min(current_row);
                                           let end = start_row.max(current_row);
                                           state.lines.iter().enumerate().filter(|(i, _)| *i >= start && *i <= end).map(|(_, l)| l.clone()).collect()
                                      } else {
                                           state.lines.get(current_row).map(|l| vec![l.clone()]).unwrap_or_default()
                                      };
                                      state.selection_start = None;
                                      
                                      let mut lines = vec![format!("Re: {}", parent_slug), "".to_string()];
                                      for line in selected_lines { lines.push(format!("> {}", line)); }
                                      lines.push("".to_string());
                                      
                                      let mut ta = TextArea::new(lines);
                                      ta.move_cursor(tui_textarea::CursorMove::Bottom);
                                      
                                      transition_to_writing = Some((
                                          ta,
                                          Some(parent_id),
                                          MoveType::Challenge,
                                          PostType::Move,
                                          WritingState { reading_state: Some((*state).clone()), focus: WritingFocus::Editor }
                                      ));
                                 },
                                 _ => {}
                             }
                        },
                        CurrentScreen::Writing(ref mut state) => {
                             // Handle Global Writing Keys that don't conflict with typing
                             match key.code {
                                 ratatui::crossterm::event::KeyCode::Tab => {
                                     if state.reading_state.is_some() {
                                         state.focus = match state.focus {
                                             WritingFocus::Article => WritingFocus::Editor,
                                             WritingFocus::Editor => WritingFocus::Article,
                                         };
                                         return true; // Handled
                                     }
                                 },
                                 ratatui::crossterm::event::KeyCode::Char('t') if key.modifiers.contains(ratatui::crossterm::event::KeyModifiers::CONTROL) => {
                                      // Toggle Move Type
                                    let next_move = match self.draft_move_type {
                                        MoveType::Challenge => MoveType::Support,
                                        MoveType::Support => MoveType::Question,
                                        MoveType::Question => MoveType::Extend,
                                        MoveType::Extend => MoveType::Challenge,
                                        _ => MoveType::Challenge,
                                    };
                                    self.draft_move_type = next_move;
                                    return true;
                                 },
                                 ratatui::crossterm::event::KeyCode::Char('p') if key.modifiers.contains(ratatui::crossterm::event::KeyModifiers::CONTROL) => {
                                     should_publish = true;
                                 },
                                 _ => {}
                             }

                             if !should_publish {
                                 match state.focus {
                                 WritingFocus::Article => {
                                     match key.code {
                                         ratatui::crossterm::event::KeyCode::Left | ratatui::crossterm::event::KeyCode::Char('h') => {
                                              self.focus = AppFocus::Sidebar;
                                         },
                                         ratatui::crossterm::event::KeyCode::Esc => {
                                             should_go_back = true;
                                         },
                                         ratatui::crossterm::event::KeyCode::Down | ratatui::crossterm::event::KeyCode::Char('j') => {
                                             if let Some(ref mut read_state) = state.reading_state {
                                                  if !read_state.lines.is_empty() && read_state.cursor_row < read_state.lines.len() - 1 {
                                                      read_state.cursor_row += 1;
                                                      if read_state.cursor_row > read_state.scroll_offset as usize + 15 {
                                                           read_state.scroll_offset += 1;
                                                      }
                                                  }
                                             }
                                         },
                                         ratatui::crossterm::event::KeyCode::Up | ratatui::crossterm::event::KeyCode::Char('k') => {
                                             if let Some(ref mut read_state) = state.reading_state {
                                                 if read_state.cursor_row > 0 {
                                                     read_state.cursor_row -= 1;
                                                     if read_state.cursor_row < read_state.scroll_offset as usize {
                                                         read_state.scroll_offset = read_state.scroll_offset.saturating_sub(1);
                                                     }
                                                 }
                                             }
                                         },
                                         ratatui::crossterm::event::KeyCode::Char('v') => {
                                             if let Some(ref mut read_state) = state.reading_state {
                                                 if read_state.selection_start.is_some() {
                                                     read_state.selection_start = None;
                                                 } else {
                                                     read_state.selection_start = Some(read_state.cursor_row);
                                                 }
                                             }
                                         },
                                         ratatui::crossterm::event::KeyCode::Enter | ratatui::crossterm::event::KeyCode::Char('i') => {
                                              // Quote inclusion logic (TODO: Implement appending to editor)
                                         },
                                         _ => {}
                                     }
                                 },
                                 WritingFocus::Editor => {
                                      match key.code {
                                          ratatui::crossterm::event::KeyCode::Esc => {
                                              should_go_back = true;
                                          },
                                          _ => {
                                              self.textarea.input(key);
                                          }
                                      }
                                 }
                             }
                         }
                    }
                }
            }
                }

            
            // Execute Transitions
            if let Some((ta, pid, mt, pt, ws)) = transition_to_writing {
                self.textarea = ta;
                self.draft_parent_id = pid;
                self.draft_move_type = mt;
                self.draft_post_type = pt;
                self.current_screen = CurrentScreen::Writing(ws);
                self.focus = AppFocus::Main;
            } else if switch_to_graph {
                 self.load_graph().await;
                 self.focus = AppFocus::Main;
            }

            
            // Handle Resume Draft Logic (special case)
            if self.focus == AppFocus::Main {
                if let CurrentScreen::Home = self.current_screen {
                     if key.code == ratatui::crossterm::event::KeyCode::Char('d') {
                         self.current_screen = CurrentScreen::Writing(WritingState {
                             reading_state: None,
                             focus: WritingFocus::Editor
                         });
                     }
                }
            }
            
            // Execute Pending Actions (which needed to borrow self mutably)
            if should_go_back {
                self.go_back().await;
            }
            if should_publish {
                self.publish_post().await;
            }
            
            // For Quote we need similar logic if we implement appending to editor from article view.
        }
        false
    }

    pub async fn handle_mouse(&mut self, mouse: ratatui::crossterm::event::MouseEvent) {
        let sidebar_width = (self.terminal_size.0 as f32 * 0.2) as u16;
        
        if mouse.column < sidebar_width {
            // Sidebar Interaction
            self.focus = AppFocus::Sidebar;
            match mouse.kind {
                ratatui::crossterm::event::MouseEventKind::ScrollDown => self.next(),
                ratatui::crossterm::event::MouseEventKind::ScrollUp => self.previous(),
                ratatui::crossterm::event::MouseEventKind::Down(ratatui::crossterm::event::MouseButton::Left) => {
                    // Calculate index based on row? 
                    // List widget scrolling makes this hard without tracking offset.
                    // For now, simpler interaction: Click means "Focus Sidebar".
                    // If we want "Click to Select", we need to know the offset of the list state.
                    // Let's stick to simple scrolling or mapped click if possible.
                    // But we don't store list offset easily accessible (it is in ListState but internal?).
                    // actually list_state.offset() is not public in older ratatui? 
                    // Let's just focus sidebar on click.
                    // And maybe trigger select if same item?
                    // For now: Focus.
                },
                _ => {},
            }
        } else {
            // Main Content Interaction
            self.focus = AppFocus::Main;
            match &mut self.current_screen {
                CurrentScreen::Home => {
                    // Empty main area, maybe nothing to do.
                },
                CurrentScreen::Reading(ref mut state) => {
                     match state.focused_pane {
                         ReadingPane::Article => {
                             // .. existing article mouse logic (scrolling?) ..
                         },
                         ReadingPane::Pulse => {
                             match mouse.kind {
                                ratatui::crossterm::event::MouseEventKind::ScrollDown => {
                                     if !state.content.replies.is_empty() {
                                         let i = match state.pulse_list_state.selected() {
                                             Some(i) => if i >= state.content.replies.len() - 1 { 0 } else { i + 1 },
                                             None => 0,
                                         };
                                         state.pulse_list_state.select(Some(i));
                                     }
                                },
                                ratatui::crossterm::event::MouseEventKind::ScrollUp => {
                                     if !state.content.replies.is_empty() {
                                         let i = match state.pulse_list_state.selected() {
                                             Some(i) => if i == 0 { state.content.replies.len() - 1 } else { i - 1 },
                                             None => 0,
                                         };
                                         state.pulse_list_state.select(Some(i));
                                     }
                                },
                                _ => {}
                             }
                         }
                     }
                },
                CurrentScreen::Writing(ref mut state) => {
                     let split_y = (self.terminal_size.1 as f32 * 0.6) as u16;
                     
                     if mouse.kind == ratatui::crossterm::event::MouseEventKind::Down(ratatui::crossterm::event::MouseButton::Left) {
                         if mouse.row < split_y {
                             state.focus = WritingFocus::Article;
                         } else {
                             state.focus = WritingFocus::Editor;
                         }
                     }
                     
                     match state.focus {
                         WritingFocus::Article => {
                             if let Some(ref mut read_state) = state.reading_state {
                                  match mouse.kind {
                                      ratatui::crossterm::event::MouseEventKind::ScrollDown => {
                                          read_state.scroll_offset += 1;
                                      },
                                      ratatui::crossterm::event::MouseEventKind::ScrollUp => {
                                          read_state.scroll_offset = read_state.scroll_offset.saturating_sub(1);
                                      },
                                      _ => {}
                                  }
                             }
                         },
                         WritingFocus::Editor => {
                             self.textarea.input(mouse);
                         }
                     }
                },
                CurrentScreen::Graph(ref mut state) => {
                     match mouse.kind {
                         ratatui::crossterm::event::MouseEventKind::ScrollDown => {
                             if !state.flattened_nodes.is_empty() {
                                 let i = match state.list_state.selected() {
                                     Some(i) => if i >= state.flattened_nodes.len() - 1 { 0 } else { i + 1 },
                                     None => 0,
                                 };
                                 state.list_state.select(Some(i));
                             }
                         },
                         ratatui::crossterm::event::MouseEventKind::ScrollUp => {
                             if !state.flattened_nodes.is_empty() {
                                 let i = match state.list_state.selected() {
                                     Some(i) => if i == 0 { state.flattened_nodes.len() - 1 } else { i - 1 },
                                     None => 0,
                                 };
                                 state.list_state.select(Some(i));
                             }
                         },
                         _ => {}
                     }
                }
            }
        }
    }
    pub async fn navigate_to_post(&mut self, post_id: Uuid) {
         // Push current post to history if we are currently reading
         if let CurrentScreen::Reading(ref state) = self.current_screen {
             self.history.push(state.content.metadata.id);
         }

         match self.api_client.fetch_post_content(post_id).await {
             Ok(content) => {
                  let mut pulse_state = ListState::default();
                  if !content.replies.is_empty() {
                      pulse_state.select(Some(0));
                  }
                  
                  let lines = content.content.split('\n').map(|s| s.to_string()).collect();
                  
                  self.current_screen = CurrentScreen::Reading(ReadingState {
                      content,
                      focused_pane: ReadingPane::Article, 
                      pulse_list_state: pulse_state,
                      lines,
                      cursor_row: 0,
                      scroll_offset: 0,
                      selection_start: None,
                  });
                  self.focus = AppFocus::Main;
             }
             Err(e) => tracing::error!("Failed to fetch post content: {}", e),
         }
    }

    pub async fn go_back(&mut self) {
        if let Some(prev_id) = self.history.pop() {
            // Navigate without pushing to history (special internal logic)
            // But navigate_to_post pushes... we need to avoid that.
            // Let's refactor: separate fetch logic from history push logic?
            // Or just manually fetch here.
            // Copied fetch logic:
            
            match self.api_client.fetch_post_content(prev_id).await {
                 Ok(content) => {
                      let mut pulse_state = ListState::default();
                      if !content.replies.is_empty() {
                          pulse_state.select(Some(0));
                      }
                      
                      let lines = content.content.split('\n').map(|s| s.to_string()).collect();
                      
                      self.current_screen = CurrentScreen::Reading(ReadingState {
                          content,
                          focused_pane: ReadingPane::Article, 
                          pulse_list_state: pulse_state,
                          lines,
                          cursor_row: 0,
                          scroll_offset: 0,
                          selection_start: None,
                      });
                      self.focus = AppFocus::Main;
                 }
                 Err(e) => tracing::error!("Failed to fetch post content on back: {}", e),
            }
        } else {
            // If history empty, go Home or Sidebar?
            // User said "back button just exits".
            // If no history, maybe we go Home (Sidebar focus, Empty Main)?
            self.current_screen = CurrentScreen::Home;
            self.focus = AppFocus::Sidebar;
        }
    }
    pub fn reset_to_home(&mut self) {
        self.history.clear();
        self.current_screen = CurrentScreen::Home;
        self.focus = AppFocus::Sidebar;
    }
}

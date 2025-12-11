use serde::{Deserialize, Serialize};
use uuid::Uuid;
use chrono::{DateTime, Utc};

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
pub struct User {
    pub id: Uuid,
    pub username: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, Deserialize, Clone, Copy, PartialEq, Default)]
pub enum PostType {
    #[default]
    Article,
    Move,
}

#[derive(Debug, Serialize, Deserialize, Clone, Copy, PartialEq, Default)]
pub enum MoveType {
    #[default]
    None,
    Challenge,
    Support,
    Question,
    Extend,
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
pub struct Post {
    pub id: Uuid,
    pub title: String,
    pub slug: String,
    pub author_id: Uuid,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    /// The Git commit hash of the latest version of this post's content
    pub content_commit_hash: Option<String>,
    
    // Dialectic Fields
    #[serde(default)]
    pub post_type: PostType,
    #[serde(default)]
    pub move_type: MoveType,
    pub parent_id: Option<Uuid>,
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
pub struct CreatePostRequest {
    pub title: String,
    pub content: String,
    pub author_id: Uuid,
    
    // Dialectic Fields
    #[serde(default)]
    pub post_type: PostType,
    #[serde(default)]
    pub move_type: MoveType,
    pub parent_id: Option<Uuid>,
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
pub struct PostContent {
    pub metadata: Post,
    #[serde(default)]
    pub replies: Vec<Post>,
    pub content: String, // Markdown content
}

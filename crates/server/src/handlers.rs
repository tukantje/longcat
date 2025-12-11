use axum::{
    extract::{Path, State},
    http::StatusCode,
    Json,
};
use core::{CreatePostRequest, Post, PostContent};
use crate::AppState;
use uuid::Uuid;
use chrono::Utc;

// Helper parsing functions
fn parse_post_type(s: &str) -> core::PostType {
    match s {
        "Article" => core::PostType::Article,
        "Move" => core::PostType::Move,
        _ => core::PostType::Article,
    }
}
fn parse_move_type(s: &str) -> core::MoveType {
    match s {
        "Challenge" => core::MoveType::Challenge,
        "Support" => core::MoveType::Support,
        "Question" => core::MoveType::Question,
        "Extend" => core::MoveType::Extend,
        _ => core::MoveType::None,
    }
}

pub async fn create_post(
    State(state): State<AppState>,
    Json(payload): Json<CreatePostRequest>,
) -> Result<Json<Post>, (StatusCode, String)> {
    let slug = payload.title.to_lowercase().replace(" ", "-");
    let post_id = Uuid::new_v4();
    let now = Utc::now();

    // 1. Save content to Git
    let commit_hash = state.git_store.save_post(
        &slug, 
        &payload.content, 
        "System User", 
        "user@system.local"
    ).map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    // 2. Save metadata to DB
    let post = Post {
        id: post_id,
        title: payload.title,
        slug: slug.clone(),
        author_id: payload.author_id,
        created_at: now,
        updated_at: now,
        content_commit_hash: Some(commit_hash),
        post_type: payload.post_type,
        move_type: payload.move_type,
        parent_id: payload.parent_id,
    };

    let id_str = post.id.to_string();
    let author_id_str = post.author_id.to_string();
    let parent_id_str = post.parent_id.map(|id| id.to_string());
    
    let post_type_str = format!("{:?}", post.post_type);
    let move_type_str = format!("{:?}", post.move_type);

    sqlx::query!(
        "INSERT INTO posts (id, title, slug, author_id, created_at, updated_at, content_commit_hash, post_type, move_type, parent_id)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        id_str,
        post.title,
        post.slug,
        author_id_str,
        post.created_at,
        post.updated_at,
        post.content_commit_hash,
        post_type_str,
        move_type_str,
        parent_id_str
    )
    .execute(&state.db)
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    Ok(Json(post))
}

use sqlx::Row;

pub async fn list_posts(
    State(state): State<AppState>,
) -> Result<Json<Vec<Post>>, (StatusCode, String)> {
    let posts = sqlx::query("SELECT id, title, slug, author_id, created_at, updated_at, content_commit_hash, post_type, move_type, parent_id FROM posts")
        .map(|row: sqlx::sqlite::SqliteRow| {
            let id_str: String = row.get("id");
            let author_id_str: String = row.get("author_id");
            let parent_id_str: Option<String> = row.get("parent_id");
            let post_type_str: String = row.get("post_type");
            let move_type_str: String = row.get("move_type");
            
            Ok(Post {
                id: Uuid::parse_str(&id_str).unwrap_or_default(),
                title: row.get("title"),
                slug: row.get("slug"),
                author_id: Uuid::parse_str(&author_id_str).unwrap_or_default(),
                created_at: row.get("created_at"),
                updated_at: row.get("updated_at"),
                content_commit_hash: row.get("content_commit_hash"),
                post_type: parse_post_type(&post_type_str),
                move_type: parse_move_type(&move_type_str),
                parent_id: parent_id_str.and_then(|s| Uuid::parse_str(&s).ok()),
            })
        })
        .fetch_all(&state.db)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
        .into_iter()
        .collect::<Result<Vec<Post>, _>>()
        .map_err(|e: anyhow::Error| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    Ok(Json(posts))
}

pub async fn get_post(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<Json<PostContent>, (StatusCode, String)> {
    let id_str = id.to_string();
    let post = sqlx::query("SELECT id, title, slug, author_id, created_at, updated_at, content_commit_hash, post_type, move_type, parent_id FROM posts WHERE id = ?")
        .bind(&id_str)
        .map(|row: sqlx::sqlite::SqliteRow| {
            let id_str: String = row.get("id");
            let author_id_str: String = row.get("author_id");
            let parent_id_str: Option<String> = row.get("parent_id");
            let post_type_str: String = row.get("post_type");
            let move_type_str: String = row.get("move_type");
            
            Post {
                id: Uuid::parse_str(&id_str).unwrap_or_default(),
                title: row.get("title"),
                slug: row.get("slug"),
                author_id: Uuid::parse_str(&author_id_str).unwrap_or_default(),
                created_at: row.get("created_at"),
                updated_at: row.get("updated_at"),
                content_commit_hash: row.get("content_commit_hash"),
                post_type: parse_post_type(&post_type_str),
                move_type: parse_move_type(&move_type_str),
                parent_id: parent_id_str.and_then(|s| Uuid::parse_str(&s).ok()),
            }
        })
        .fetch_optional(&state.db)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
        .ok_or((StatusCode::NOT_FOUND, "Post not found".to_string()))?;

    // Fetch replies
    let replies = sqlx::query("SELECT id, title, slug, author_id, created_at, updated_at, content_commit_hash, post_type, move_type, parent_id FROM posts WHERE parent_id = ?")
        .bind(&id_str)
        .map(|row: sqlx::sqlite::SqliteRow| {
            let id_str: String = row.get("id");
            let author_id_str: String = row.get("author_id");
            let parent_id_str: Option<String> = row.get("parent_id");
            let post_type_str: String = row.get("post_type");
            let move_type_str: String = row.get("move_type");
            
            Post {
                id: Uuid::parse_str(&id_str).unwrap_or_default(),
                title: row.get("title"),
                slug: row.get("slug"),
                author_id: Uuid::parse_str(&author_id_str).unwrap_or_default(),
                created_at: row.get("created_at"),
                updated_at: row.get("updated_at"),
                content_commit_hash: row.get("content_commit_hash"),
                post_type: parse_post_type(&post_type_str),
                move_type: parse_move_type(&move_type_str),
                parent_id: parent_id_str.and_then(|s| Uuid::parse_str(&s).ok()),
            }
        })
        .fetch_all(&state.db)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let content = state.git_store.get_post_content(&post.slug)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    Ok(Json(PostContent {
        metadata: post,
        replies,
        content,
    }))
}

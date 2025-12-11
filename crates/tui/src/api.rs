use anyhow::Result;
use reqwest::Client;
use longcat_core::{Post, PostContent, CreatePostRequest};
use uuid::Uuid;

pub struct ApiClient {
    client: Client,
    base_url: String,
}

impl ApiClient {
    pub fn new(base_url: String) -> Self {
        Self {
            client: Client::new(),
            base_url,
        }
    }

    pub async fn fetch_posts(&self) -> Result<Vec<Post>> {
        let url = format!("{}/posts", self.base_url);
        let posts = self.client.get(&url).send().await?.json().await?;
        Ok(posts)
    }

    pub async fn fetch_post_content(&self, id: Uuid) -> Result<PostContent> {
        let url = format!("{}/posts/{}", self.base_url, id);
        let content = self.client.get(&url).send().await?.json().await?;
        Ok(content)
    }

    pub async fn create_post(&self, req: CreatePostRequest) -> Result<Post> {
        let url = format!("{}/posts", self.base_url);
        let post = self.client.post(&url).json(&req).send().await?.json().await?;
        Ok(post)
    }
}

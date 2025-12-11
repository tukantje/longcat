use anyhow::{Context, Result};
use git2::{Repository, Signature};
use std::path::{Path, PathBuf};

#[derive(Clone)]
pub struct GitStorage {
    repo_path: PathBuf,
}

impl GitStorage {
    pub fn new(path: impl AsRef<Path>) -> Result<Self> {
        let repo_path = path.as_ref().to_path_buf();
        // Ensure repo exists
        if !repo_path.exists() {
             std::fs::create_dir_all(&repo_path)?;
             Repository::init(&repo_path).context("Failed to init git repo")?;
        } else {
            // Check if it is a git repo, if not init
             if Repository::open(&repo_path).is_err() {
                 Repository::init(&repo_path).context("Failed to init git repo")?;
             }
        }
        
        Ok(Self { repo_path })
    }

    fn open_repo(&self) -> Result<Repository> {
        Repository::open(&self.repo_path).context("Failed to open git repo")
    }

    pub fn save_post(&self, slug: &str, content: &str, author: &str, email: &str) -> Result<String> {
        let repo = self.open_repo()?;
        let mut index = repo.index()?;
        
        // Write content to file in the repo dir
        let file_path = self.repo_path.join(format!("{}.md", slug));
        std::fs::write(&file_path, content).context("Failed to write post file")?;
        
        // Add to git index
        let filename = format!("{}.md", slug);
        let relative_path = Path::new(&filename);
        index.add_path(relative_path)?;
        index.write()?;
        
        let tree_id = index.write_tree()?;
        let tree = repo.find_tree(tree_id)?;
        
        let signature = Signature::now(author, email)?;
        
        // Check if we have a parent commit (HEAD)
        let parent_commit = match repo.head() {
            Ok(head) => Some(head.peel_to_commit()?),
            Err(_) => None, 
        };
        
        let parents = match &parent_commit {
            Some(c) => vec![c],
            None => vec![],
        };
        
        let oid = repo.commit(
            Some("HEAD"),
            &signature,
            &signature,
            &format!("Update post: {}", slug),
            &tree,
            &parents,
        )?;
        
        Ok(oid.to_string())
    }

    pub fn get_post_content(&self, slug: &str) -> Result<String> {
        let file_path = self.repo_path.join(format!("{}.md", slug));
        std::fs::read_to_string(file_path).context("Failed to read post file")
    }
}

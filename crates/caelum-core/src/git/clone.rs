//! Local checkout preparation. Publish only a complete checkout, without replacing
//! a destination that appeared while Git was running.
use super::{repository, GitClient};
#[cfg(test)]
mod tests;
use std::{
    fs,
    io::Read,
    os::unix::process::CommandExt,
    path::{Component, Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, TryRecvError},
        Arc, Mutex,
    },
    thread,
    time::Duration,
};

#[derive(Clone, Debug)]
pub struct Repository {
    url: String,
    name: String,
}

impl Repository {
    pub fn parse(input: &str) -> Option<Self> {
        let input = input.trim().trim_end_matches('/');
        let url = if repository::valid(input) {
            input.to_owned()
        } else {
            let (owner, repo) = input.split_once('/')?;
            if [owner, repo].iter().any(|part| {
                part.is_empty()
                    || part.starts_with('-')
                    || matches!(*part, "." | "..")
                    || !part
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
            }) || owner.starts_with('.')
                || input.len() > 2000
            {
                return None;
            }
            format!("https://github.com/{input}")
        };
        let leaf = url.rsplit(['/', ':']).next()?;
        let name = leaf.strip_suffix(".git").unwrap_or(leaf);
        if matches!(name, "" | "." | ".." | ".git") || name.starts_with('-') {
            return None;
        }
        let repo = Self {
            name: name.to_owned(),
            url,
        };
        let id = repo.identity();
        if id.starts_with("github.com/") && id.split('/').count() != 3 {
            return None;
        }
        Some(repo)
    }

    pub fn destination(&self, root: &str) -> String {
        let root = if root.trim().is_empty() {
            "~/Projects"
        } else {
            root.trim()
        };
        Path::new(root)
            .join(&self.name)
            .to_string_lossy()
            .into_owned()
    }

    fn identity(&self) -> String {
        let url = self.url.trim_end_matches('/');
        let url = url.strip_suffix(".git").unwrap_or(url);
        let url = url
            .strip_prefix("https://")
            .or_else(|| url.strip_prefix("ssh://"))
            .unwrap_or(url);
        let url = url.strip_prefix("git@").unwrap_or(url);
        let url = if self.url.starts_with("git@") {
            url.replacen(':', "/", 1)
        } else {
            url.into()
        };
        if url.to_ascii_lowercase().starts_with("github.com/") {
            url.to_ascii_lowercase()
        } else {
            url
        }
    }
}

fn destination(input: &str) -> Result<PathBuf, String> {
    let input = input.trim();
    let path = match input.strip_prefix("~/") {
        Some(rest) if !rest.starts_with('/') => std::env::home_dir()
            .ok_or("Cannot find your home directory.")?
            .join(rest),
        _ => PathBuf::from(input),
    };
    if !path.is_absolute()
        || path.file_name().is_none()
        || input.chars().any(char::is_control)
        || path
            .components()
            .any(|c| c == Component::ParentDir || c.as_os_str() == ".git")
    {
        return Err("Choose an absolute destination outside .git, without ‘..’.".into());
    }
    Ok(path)
}

#[derive(Clone)]
pub struct Plan {
    repo: Repository,
    pub path: PathBuf,
    pub existing: bool,
}

pub enum Outcome {
    Ready(Plan),
    Open {
        path: String,
        setup: Option<crate::project_config::ProjectConfig>,
    },
}

pub struct Request {
    worker: Arc<Worker>,
    result: Receiver<Result<Outcome, String>>,
}

#[derive(Default)]
struct Worker {
    cancel: AtomicBool,
    progress: Mutex<Option<String>>,
}

impl Drop for Request {
    fn drop(&mut self) {
        self.worker.cancel.store(true, Ordering::Release);
    }
}

impl Request {
    pub fn progress(&self) -> Option<String> {
        self.worker.progress.lock().ok()?.clone()
    }

    pub fn poll(&self) -> Option<Result<Outcome, String>> {
        match self.result.try_recv() {
            Ok(result) => Some(result),
            Err(TryRecvError::Disconnected) => Some(Err("Checkout worker stopped.".into())),
            Err(TryRecvError::Empty) => None,
        }
    }

    fn spawn(
        work: impl FnOnce(Arc<Worker>) -> Result<Outcome, String> + Send + 'static,
        wake: impl FnOnce() + Send + 'static,
    ) -> Result<Self, String> {
        let (tx, result) = mpsc::channel();
        let worker = Arc::new(Worker::default());
        let handle = worker.clone();
        thread::Builder::new()
            .name("local-checkout".into())
            .spawn(move || {
                if tx.send(work(handle)).is_ok() {
                    wake();
                }
            })
            .map_err(|_| "Could not start checkout worker.")?;
        Ok(Self { worker, result })
    }

    pub fn inspect(
        repo: Repository,
        input: String,
        projects: Vec<String>,
        wake: impl FnOnce() + Send + 'static,
    ) -> Result<Self, String> {
        Self::spawn(
            move |worker| {
                let path = destination(&input)?;
                let git = GitClient::new();
                for path in
                    std::iter::once(path.clone()).chain(projects.into_iter().map(PathBuf::from))
                {
                    if worker.cancel.load(Ordering::Acquire) {
                        return Err("Cancelled".into());
                    }
                    if git.matches_origin(&path, &repo) {
                        return Ok(Outcome::Ready(Plan {
                            repo,
                            path,
                            existing: true,
                        }));
                    }
                }
                check_free(&path)?;
                Ok(Outcome::Ready(Plan {
                    repo,
                    path,
                    existing: false,
                }))
            },
            wake,
        )
    }

    pub fn open(plan: Plan, wake: impl FnOnce() + Send + 'static) -> Result<Self, String> {
        Self::spawn(
            move |worker| {
                let git = GitClient::new();
                if plan.existing {
                    if !git.matches_origin(&plan.path, &plan.repo) {
                        return Err("The checkout changed. Check the destination again.".into());
                    }
                } else {
                    git.clone_into(&plan, &worker)?;
                }
                let path = plan
                    .path
                    .canonicalize()
                    .map_err(|_| "Could not open the checkout.")?;
                let path = path
                    .into_os_string()
                    .into_string()
                    .map_err(|_| "The checkout path is not UTF-8.")?;
                let setup = if plan.existing {
                    None
                } else {
                    crate::project_config::load(&path).ok().flatten()
                };
                Ok(Outcome::Open { path, setup })
            },
            wake,
        )
    }
}

fn check_free(path: &Path) -> Result<(), String> {
    match path.symlink_metadata() {
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Ok(_) => Err("Destination already exists. Choose another folder.".into()),
        Err(_) => Err("Cannot access the destination. Check folder permissions.".into()),
    }
}

impl GitClient {
    fn matches_origin(&self, path: &Path, repo: &Repository) -> bool {
        if !path.is_absolute() || !path.join(".git").exists() {
            return false;
        }
        Command::new(&self.executable)
            .current_dir(path)
            .args(["config", "--local", "--get", "remote.origin.url"])
            .output()
            .ok()
            .filter(|o| o.status.success())
            .and_then(|o| {
                let url = std::str::from_utf8(&o.stdout).ok()?.trim();
                repository::valid(url).then(|| Repository::parse(url))?
            })
            .is_some_and(|origin| origin.identity() == repo.identity())
    }

    fn clone_into(&self, plan: &Plan, worker: &Arc<Worker>) -> Result<(), String> {
        check_free(&plan.path)?;
        let parent = plan.path.parent().ok_or("Invalid destination.")?;
        fs::create_dir_all(parent).map_err(|_| "Cannot create the projects folder.")?;
        let stage = tempfile::Builder::new()
            .prefix(".caelum-clone-")
            .tempdir_in(parent)
            .map_err(|_| "Cannot write to the projects folder.")?;
        let checkout = stage.path().join("checkout");
        let mut child = Command::new(&self.executable)
            .args([
                "-c",
                "core.hooksPath=/dev/null",
                "clone",
                "--progress",
                "--template=",
                "--",
                &plan.repo.url,
            ])
            .arg(&checkout)
            .process_group(0)
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_ALLOW_PROTOCOL", "https:ssh")
            .env("LC_ALL", "C")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|_| "Could not start Git. Check your Git installation.")?;
        let stderr = child.stderr.take().unwrap();
        let progress = worker.clone();
        let reader = thread::spawn(move || diagnostics(stderr, &progress));
        let status = loop {
            if worker.cancel.load(Ordering::Acquire) {
                if let Some(group) = rustix::process::Pid::from_raw(child.id() as i32) {
                    let _ =
                        rustix::process::kill_process_group(group, rustix::process::Signal::KILL);
                }
                let _ = child.kill();
                let _ = child.wait();
                return Err("Cancelled".into());
            }
            if let Some(status) = child.try_wait().map_err(|_| "Could not wait for Git.")? {
                break status;
            }
            thread::sleep(Duration::from_millis(50));
        };
        let auth = reader.join().unwrap_or_default();
        if !status.success() {
            return Err(if auth {
                "Check the repository address and your Git credentials or SSH access."
            } else {
                "Clone failed. Check the network, repository address and disk space."
            }
            .into());
        }
        if worker.cancel.load(Ordering::Acquire) {
            return Err("Cancelled".into());
        }
        use rustix::fs::{renameat_with, RenameFlags, CWD};
        renameat_with(CWD, &checkout, CWD, &plan.path, RenameFlags::NOREPLACE).map_err(|_| {
            "Cannot publish checkout. Check destination conflicts and permissions.".into()
        })
    }
}

// Never surface raw Git diagnostics: credential helpers and URL rewrites may add secrets.
fn diagnostics(stderr: impl Read, worker: &Worker) -> bool {
    let mut auth = false;
    let mut line = Vec::new();
    for byte in std::io::BufReader::new(stderr)
        .bytes()
        .map_while(Result::ok)
        .chain(std::iter::once(b'\n'))
    {
        if !matches!(byte, b'\r' | b'\n') {
            if line.len() < 1024 {
                line.push(byte);
            }
            continue;
        }
        let text = String::from_utf8_lossy(&line);
        let lower = text.to_ascii_lowercase();
        auth |= [
            "authentication",
            "permission denied",
            "username",
            "publickey",
            "not found",
        ]
        .iter()
        .any(|s| lower.contains(s));
        if let Some(label) = progress_label(&text) {
            *worker.progress.lock().unwrap() = Some(label);
        }
        line.clear();
    }
    auth
}

fn progress_label(text: &str) -> Option<String> {
    let (phase, tail) = text.split_once(':')?;
    if !matches!(
        phase,
        "Receiving objects" | "Resolving deltas" | "Updating files"
    ) {
        return None;
    }
    let (pct, _) = tail.trim().split_once('%')?;
    let percent = pct.parse::<u8>().ok()?;
    (percent <= 100).then(|| format!("{phase} · {percent}%"))
}

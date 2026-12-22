use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, PoisonError};

use anyhow::{Context as _, Result};
use tokio::sync::mpsc::UnboundedSender;
use zaseo_repo::{self as repo, Cancel};

use crate::state::event::Event;
use crate::state::job::{DiffSource, Job, Outcome};

/// Runs jobs in the background:
///
/// - Changes to the index run one after another, as git would refuse them.
/// - A load that is already running runs once more when it ends, however often
///   it was asked for meanwhile.
/// - A newer search or shown diff takes the place of the one before.
pub(super) struct Jobs {
    events: UnboundedSender<Event>,
    changes: Sender<(PathBuf, Job)>,
    loads: Arc<Mutex<Vec<Load>>>,
    search: Cancel,
    shown_diff: Arc<Mutex<u64>>,
}

#[derive(Debug, PartialEq)]
struct Load {
    root: PathBuf,
    job: Job,
    runs_again: bool,
}

/// These run one after another: they change files or the index.
fn changes_index(job: &Job) -> bool {
    matches!(
        job,
        Job::Stage(_)
            | Job::Unstage(_)
            | Job::StageAll
            | Job::UnstageAll
            | Job::Restore(_)
            | Job::Commit { .. }
            | Job::Pull
            | Job::Replace { .. }
            | Job::RunStackCommand(_)
    )
}

fn is_repeatable(job: &Job) -> bool {
    matches!(
        job,
        Job::LoadStatus
            | Job::LoadHistory { .. }
            | Job::ListDirectory { .. }
            | Job::ListFiles
            | Job::LoadPullRequest
            | Job::LoadDiff {
                is_update: true,
                ..
            }
    )
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Jobs {
    pub(super) fn new(events: UnboundedSender<Event>) -> Self {
        let (changes, queue) = std::sync::mpsc::channel::<(PathBuf, Job)>();
        std::thread::spawn({
            let events = events.clone();
            move || {
                for (root, job) in queue {
                    report(&events, root, job, &Cancel::default());
                }
            }
        });
        Self {
            events,
            changes,
            loads: Arc::default(),
            search: Cancel::default(),
            shown_diff: Arc::default(),
        }
    }

    pub(super) fn start(&mut self, root: PathBuf, job: Job) {
        if changes_index(&job) {
            self.changes.send((root, job)).ok();
        } else if is_repeatable(&job) {
            self.start_load(root, job);
        } else if matches!(job, Job::LoadDiff { .. }) {
            self.start_shown_diff(root, job);
        } else {
            if matches!(job, Job::Search { .. }) {
                self.search.cancel();
                self.search = Cancel::default();
            }
            let events = self.events.clone();
            let cancel = self.search.clone();
            tokio::task::spawn_blocking(move || report(&events, root, job, &cancel));
        }
    }

    fn start_load(&self, root: PathBuf, job: Job) {
        let mut loads = lock(&self.loads);
        let running = loads
            .iter_mut()
            .find(|load| load.root == root && load.job == job);
        if let Some(load) = running {
            load.runs_again = true;
            return;
        }
        loads.push(Load {
            root: root.clone(),
            job: job.clone(),
            runs_again: false,
        });
        drop(loads);
        let events = self.events.clone();
        let loads = self.loads.clone();
        tokio::task::spawn_blocking(move || {
            loop {
                report(&events, root.clone(), job.clone(), &Cancel::default());
                if !take_rerun(&mut lock(&loads), &root, &job) {
                    return;
                }
            }
        });
    }

    fn start_shown_diff(&self, root: PathBuf, job: Job) {
        let newest = self.shown_diff.clone();
        let number = {
            let mut newest = lock(&newest);
            *newest += 1;
            *newest
        };
        let events = self.events.clone();
        tokio::task::spawn_blocking(move || {
            let event = perform(root, job, &Cancel::default());
            if *lock(&newest) == number {
                events.send(event).ok();
            }
        });
    }
}

/// Whether the load was asked for again; if not, it is over.
fn take_rerun(loads: &mut Vec<Load>, root: &Path, job: &Job) -> bool {
    let Some(index) = loads
        .iter()
        .position(|load| load.root == root && load.job == *job)
    else {
        return false;
    };
    if let Some(load) = loads.get_mut(index).filter(|load| load.runs_again) {
        load.runs_again = false;
        return true;
    }
    loads.swap_remove(index);
    false
}

fn report(events: &UnboundedSender<Event>, root: PathBuf, job: Job, cancel: &Cancel) {
    events.send(perform(root, job, cancel)).ok();
}

fn perform(root: PathBuf, job: Job, cancel: &Cancel) -> Event {
    match run(&root, job, cancel) {
        Ok(outcome) => Event::Job { root, outcome },
        Err(error) => Event::JobFailed {
            root,
            message: format!("{error:#}"),
        },
    }
}

fn run(root: &Path, job: Job, cancel: &Cancel) -> Result<Outcome> {
    Ok(match job {
        Job::LoadStatus => Outcome::Status(repo::load_status(root)?),
        Job::LoadHistory { limit } => Outcome::History(repo::load_history(root, limit)?),
        Job::LoadCommitFiles { parent, sha } => Outcome::CommitFiles {
            files: repo::commit_files(root, parent.as_deref(), &sha)?,
            sha,
        },
        Job::LoadDiff { source, is_update } => Outcome::Diff {
            diff: load_diff(root, &source)?,
            source,
            is_update,
        },
        Job::ListDirectory { directory } => Outcome::Directory {
            // It may be gone by now, which looks the same as empty.
            entries: repo::list_directory(root, &directory).unwrap_or_default(),
            directory,
        },
        Job::ListFiles => Outcome::Files(repo::list_files(root)),
        Job::Search {
            generation,
            options,
        } => Outcome::Search {
            generation,
            result: repo::search(root, &options, cancel).map_err(|error| format!("{error:#}")),
        },
        Job::Replace {
            options,
            replacement,
            target,
        } => Outcome::Replaced(repo::replace(root, &options, &replacement, &target)?),
        Job::LoadPullRequest => {
            Outcome::PullRequest(repo::load_overview(root).map_err(|error| format!("{error:#}")))
        }
        Job::LoadPullRequestFiles { number } => Outcome::PullRequestFiles {
            files: repo::load_pull_request_files(root, number)?,
            number,
        },
        Job::RunStackCommand(command) => {
            repo::run_stack_command(root, &command)?;
            Outcome::StackChanged("Done")
        }
        job => return change(root, job),
    })
}

fn load_diff(root: &Path, source: &DiffSource) -> Result<repo::FileDiff> {
    match source {
        DiffSource::Worktree(entry) => repo::worktree_diff(root, entry),
        DiffSource::Commit { parent, sha, path } => {
            repo::commit_file_diff(root, parent.as_deref(), sha, path)
        }
    }
}

fn change(root: &Path, job: Job) -> Result<Outcome> {
    let mut message = None;
    match job {
        Job::CreateEntry { path } => {
            repo::create_entry(root, &path)?;
            return Ok(Outcome::Created { path });
        }
        Job::RenameEntry { from, to } => {
            repo::rename_entry(root, &from, &to)?;
            return Ok(Outcome::Renamed { to });
        }
        Job::TrashEntry { path } => {
            repo::move_to_trash(&root.join(&path)).with_context(|| format!("trashing {path}"))?;
        }
        Job::Commit { message } => {
            repo::commit(root, &message)?;
            return Ok(Outcome::Committed);
        }
        Job::Stage(paths) => repo::stage(root, &paths)?,
        Job::Unstage(paths) => repo::unstage(root, &paths)?,
        Job::StageAll => repo::stage_all(root)?,
        Job::UnstageAll => repo::unstage_all(root)?,
        Job::Restore(entry) => repo::restore(root, &entry)?,
        Job::Push {
            branch,
            has_upstream,
        } => {
            repo::push(root, &branch, has_upstream)?;
            message = Some("Pushed");
        }
        Job::Pull => {
            repo::pull(root)?;
            message = Some("Pulled");
        }
        Job::Fetch => {
            repo::fetch(root)?;
            message = Some("Fetched");
        }
        job => anyhow::bail!("{job:?} doesn't change anything"),
    }
    Ok(Outcome::Changed(message))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};
    use zaseo_repo::testing::TestRepo;

    async fn next(events: &mut UnboundedReceiver<Event>) -> Event {
        tokio::time::timeout(Duration::from_secs(20), events.recv())
            .await
            .unwrap()
            .unwrap()
    }

    #[tokio::test]
    async fn changes_happen_in_the_order_they_were_asked_for() {
        let repo = TestRepo::new();
        repo.commit("first", &[("a", "1\n")]);
        let (sender, mut events) = unbounded_channel();
        let mut jobs = Jobs::new(sender);
        for round in 0..5 {
            repo.write("a", &format!("{round} changed\n"));
            jobs.start(repo.path().into(), Job::StageAll);
            let message = format!("round {round}");
            jobs.start(repo.path().into(), Job::Commit { message });
            assert!(matches!(
                next(&mut events).await,
                Event::Job {
                    outcome: Outcome::Changed(None),
                    ..
                }
            ));
            assert!(matches!(
                next(&mut events).await,
                Event::Job {
                    outcome: Outcome::Committed,
                    ..
                }
            ));
        }
        assert_eq!(repo.git(&["rev-list", "--count", "HEAD"]).trim(), "6");
    }

    #[tokio::test]
    async fn asking_many_times_at_once_loads_at_most_twice() {
        let repo = TestRepo::new();
        repo.commit("first", &[("a", "1\n")]);
        let (sender, mut events) = unbounded_channel();
        let mut jobs = Jobs::new(sender);
        for _ in 0..20 {
            jobs.start(repo.path().into(), Job::LoadStatus);
        }
        next(&mut events).await;
        next(&mut events).await;
        let more = tokio::time::timeout(Duration::from_millis(300), events.recv());
        assert!(more.await.is_err());
        assert!(lock(&jobs.loads).is_empty());
    }

    #[tokio::test]
    async fn only_the_last_diff_asked_for_is_shown() {
        let repo = TestRepo::new();
        let names: Vec<String> = (0..10).map(|index| format!("file{index}")).collect();
        let files: Vec<(&str, &str)> = names.iter().map(|name| (name.as_str(), "x\n")).collect();
        let sha = repo.commit("first", &files);
        let (sender, mut events) = unbounded_channel();
        let mut jobs = Jobs::new(sender);
        for path in &names {
            let source = DiffSource::Commit {
                parent: None,
                sha: sha.trim().into(),
                path: path.clone(),
            };
            jobs.start(
                repo.path().into(),
                Job::LoadDiff {
                    source,
                    is_update: false,
                },
            );
        }
        let mut last = None;
        while let Ok(Some(event)) =
            tokio::time::timeout(Duration::from_secs(1), events.recv()).await
        {
            last = Some(event);
        }
        let Some(Event::Job {
            outcome: Outcome::Diff { diff, .. },
            ..
        }) = last
        else {
            panic!("{last:?}");
        };
        assert_eq!(diff.path, "file9");
    }

    #[tokio::test]
    async fn a_failure_says_why() {
        let directory = tempfile::tempdir().unwrap();
        let (sender, mut events) = unbounded_channel();
        let mut jobs = Jobs::new(sender);
        let missing = "missing".to_string();
        let job = Job::RenameEntry {
            from: missing.clone(),
            to: "other".into(),
        };
        jobs.start(directory.path().into(), job);
        let Event::JobFailed { message, .. } = next(&mut events).await else {
            panic!("renamed a missing file");
        };
        assert!(!message.is_empty());
    }
}

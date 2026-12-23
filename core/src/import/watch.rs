use super::{files, ImportList};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

const POLL: Duration = Duration::from_secs(1);
const QUIET: Duration = Duration::from_secs(3);
const PATIENCE: Duration = Duration::from_secs(30 * 60);

type Stamp = (u64, SystemTime);

pub fn downloads_folder() -> Option<PathBuf> {
    dirs::download_dir().filter(|d| d.is_dir())
}

fn exports(folder: &Path) -> HashMap<PathBuf, Stamp> {
    let Ok(entries) = std::fs::read_dir(folder) else { return HashMap::new() };
    entries
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            let kind = path.extension()?.to_str()?.to_lowercase();
            let info = entry.metadata().ok()?;
            let fits = matches!(kind.as_str(), "csv" | "zip") && info.is_file() && info.len() > 0;
            fits.then_some((path, (info.len(), info.modified().ok()?)))
        })
        .collect()
}

fn arrived(before: &HashMap<PathBuf, Stamp>, now: HashMap<PathBuf, Stamp>) -> HashMap<PathBuf, Stamp> {
    now.into_iter().filter(|(path, stamp)| before.get(path) != Some(stamp)).collect()
}

pub async fn wait(folder: &Path, poll: Duration, quiet: Duration, cancelled: impl Fn() -> bool) -> Option<Vec<ImportList>> {
    let mut before = exports(folder);
    let mut fresh = HashMap::new();
    let started = Instant::now();
    let mut changed = started;
    while started.elapsed() < PATIENCE && !cancelled() {
        tokio::time::sleep(poll).await;
        let now = arrived(&before, exports(folder));
        if now != fresh {
            fresh = now;
            changed = Instant::now();
            continue;
        }
        if fresh.is_empty() || changed.elapsed() < quiet {
            continue;
        }
        let mut paths: Vec<PathBuf> = fresh.keys().cloned().collect();
        paths.sort();
        let read = tokio::task::spawn_blocking(move || files::read(&paths)).await;
        if let Ok(Ok(lists)) = read {
            return (!cancelled()).then_some(lists);
        }
        before.extend(std::mem::take(&mut fresh));
    }
    None
}

pub async fn wait_for_export(folder: &Path, cancelled: impl Fn() -> bool) -> Option<Vec<ImportList>> {
    wait(folder, POLL, QUIET, cancelled).await
}

#[cfg(test)]
mod tests {
    use super::*;

    const SONGS: &str = "Track Name,Artist Name(s)\nUno,Ana\n";

    fn folder(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!("mochy-watch-{name}-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&path).unwrap();
        path
    }

    #[tokio::test]
    async fn picks_up_only_new_playlists() {
        let place = folder("new");
        std::fs::write(place.join("vieja.csv"), SONGS).unwrap();
        let drop = place.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(60)).await;
            std::fs::write(drop.join("facturas.csv"), "fecha,monto\n1,2\n").unwrap();
            tokio::time::sleep(Duration::from_millis(250)).await;
            std::fs::write(drop.join("liked_songs.csv.crdownload"), SONGS).unwrap();
            std::fs::write(drop.join("liked_songs.csv"), SONGS).unwrap();
            std::fs::write(drop.join("viaje.csv"), SONGS).unwrap();
        });
        let lists = wait(&place, Duration::from_millis(20), Duration::from_millis(80), || false).await.unwrap();
        let names: Vec<&str> = lists.iter().map(|l| l.name.as_str()).collect();
        assert_eq!(names, ["Liked songs", "Viaje"]);
        let _ = std::fs::remove_dir_all(place);
    }

    #[tokio::test]
    async fn stops_when_cancelled() {
        let place = folder("stop");
        assert!(wait(&place, Duration::from_millis(5), Duration::from_millis(5), || true).await.is_none());
        let _ = std::fs::remove_dir_all(place);
    }
}

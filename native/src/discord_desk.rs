use crate::youtube_desk::vault;
use std::path::Path;
use std::sync::Arc;
use vinyl_core::integrations::discord_live::{Account, Keep};

const FILE: &str = "DiscordAccount.dat";

pub fn keep(folder: &Path, changed: Arc<dyn Fn() + Send + Sync>) -> Keep {
    let path = folder.join(FILE);
    let account = std::fs::read(&path).ok().and_then(|sealed| vault::open(&sealed)).and_then(|plain| serde_json::from_slice::<Account>(&plain).ok());
    let save = move |account: Option<&Account>| {
        let done = match account {
            Some(account) => serde_json::to_vec(account).ok().and_then(|plain| vault::seal(&plain)).is_some_and(|sealed| std::fs::write(&path, sealed).is_ok()),
            None => std::fs::remove_file(&path).is_ok() || !path.exists(),
        };
        if !done {
            crate::diag::log("discord account: couldn't be saved");
        }
    };
    Keep { account, save: Box::new(save), changed }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn the_account_is_sealed_on_disk_and_leaves_no_trace() {
        let folder = std::env::temp_dir().join(format!("vinyl-discord-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let account: Account = serde_json::from_str(r#"{"access":"very-secret","refresh":"r","expires_at":5,"name":"Eddy","picture":null}"#).unwrap();
        (keep(&folder, Arc::new(|| {})).save)(Some(&account));
        let raw = std::fs::read(folder.join(FILE)).unwrap();
        assert!(!raw.windows(11).any(|w| w == b"very-secret"));
        let again = keep(&folder, Arc::new(|| {}));
        assert_eq!(again.account.as_ref(), Some(&account));
        (again.save)(None);
        assert!(!folder.join(FILE).exists());
        std::fs::remove_dir_all(folder).unwrap();
    }
}

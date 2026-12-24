use super::{cloud, pref_get, pref_set, LinkHub, PairedDevice, Response, KIND};
use crate::library::AppSettings;
use crate::youtube::account::Session;
use serde_json::{json, Value};

const SCROBBLE_SITES: [(&str, &[&str]); 2] = [("listenbrainz", &["token", "user"]), ("lastfm", &["session", "user", "key", "secret"])];

fn take_site(settings: &mut AppSettings, site: &str, fields: &[&str], given: &Value) -> bool {
    let word = |field: &str| given.get(field).and_then(Value::as_str).map(str::trim).filter(|w| !w.is_empty() && w.len() <= 256);
    let signed = pref_get(&settings.prefs, &["integrations", site, fields[0]]).and_then(Value::as_str).is_some_and(|s| !s.is_empty());
    if signed || fields.iter().any(|field| word(field).is_none()) {
        return false;
    }
    for field in fields {
        pref_set(settings, &["integrations", site, field], json!(word(field)));
    }
    true
}

impl LinkHub {
    pub(super) async fn take_accounts(&self, body: &Value, device: &PairedDevice) -> Response {
        if device.kind == "tv" || device.kind == KIND {
            return Response::status(403, "accounts only come from a phone");
        }
        let Some(given) = body.get("sealed").and_then(Value::as_str).and_then(|sealed| cloud::open_sealed(&device.key, sealed)) else {
            return Response::status(400, "couldn't open the accounts");
        };
        let mut taken = Vec::new();
        let mut settings = self.library.get_settings().await;
        for (site, fields) in SCROBBLE_SITES {
            if given.get(site).is_some_and(|sent| take_site(&mut settings, site, fields, sent)) {
                taken.push(site);
            }
        }
        if !taken.is_empty() {
            match self.library.update_settings(settings).await {
                Ok(saved) => self.emit("settings://changed", serde_json::to_value(saved).unwrap_or(Value::Null)),
                Err(error) => return Response::status(500, &error),
            }
        }
        if let Some(session) = given.get("youtube").and_then(Session::from_page) {
            taken.push("youtube");
            self.emit("link://youtube", serde_json::to_value(session).unwrap_or(Value::Null));
        }
        self.note(format!("accounts from a phone: {}", taken.join(", ")));
        Response::json(&json!({ "taken": taken }))
    }
}

#[cfg(test)]
mod tests {
    use super::super::{auth, http, LocalMusic, Request};
    use super::*;
    use crate::library::Library;
    use base64::Engine;
    use ring::{aead, hmac};
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};

    type Told = Arc<Mutex<Vec<(String, Value)>>>;

    fn seal(key: &str, given: &Value) -> String {
        let lock = hmac::sign(&hmac::Key::new(hmac::HMAC_SHA256, key.as_bytes()), b"mochy-seal-v1");
        let key = aead::LessSafeKey::new(aead::UnboundKey::new(&aead::AES_256_GCM, lock.as_ref()).unwrap());
        let mut body = given.to_string().into_bytes();
        key.seal_in_place_append_tag(aead::Nonce::assume_unique_for_key([7; 12]), aead::Aad::empty(), &mut body).unwrap();
        base64::engine::general_purpose::STANDARD.encode([vec![7; 12], body].concat())
    }

    async fn paired(kind: &str) -> (Arc<LinkHub>, Told) {
        let folder = std::env::temp_dir().join(format!("vinyl-accounts-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&folder).unwrap();
        let hub = LinkHub::new(Library::open(folder.join("Library.json")), LocalMusic::new(&folder));
        let told: Told = Arc::default();
        let kept = told.clone();
        let _ = hub.events.set(Box::new(move |event, payload| kept.lock().unwrap().push((event.to_string(), payload))));
        let device = json!({ "id": "android", "name": "Phone", "key": "secret", "kind": kind, "pairedAt": 0, "lastSeenAt": 0, "port": 1 });
        hub.store.write().await.devices.push(serde_json::from_value(device).unwrap());
        (hub, told)
    }

    async fn send(hub: &Arc<LinkHub>, signed_with: &str, sealed: String) -> http::Response {
        let body = json!({ "sealed": sealed }).to_string().into_bytes();
        let header = auth::header("android", signed_with, "POST", "http://10.0.0.2:47801/accounts", &body, 0);
        let headers = HashMap::from([(auth::HEADER.to_string(), header)]);
        let request = Request { method: "POST".into(), path: "/accounts".into(), query: HashMap::new(), headers, body, remote: "127.0.0.1".parse().unwrap() };
        hub.clone().route(request).await
    }

    fn given() -> Value {
        json!({
            "youtube": { "cookie": "SAPISID=very-secret; SID=x", "visitor": "v", "index": "0" },
            "listenbrainz": { "token": "lb-token", "user": "someone" },
            "lastfm": { "session": "fm", "user": "someone", "key": "", "secret": "" },
        })
    }

    #[tokio::test]
    async fn a_phone_hands_over_its_accounts() {
        let (hub, told) = paired("phone").await;
        assert_eq!(send(&hub, "secret", seal("secret", &given())).await.status, 200);
        let settings = hub.library.get_settings().await;
        assert_eq!(settings.prefs["integrations"]["listenbrainz"], json!({ "token": "lb-token", "user": "someone" }));
        assert!(settings.prefs["integrations"].get("lastfm").is_none());
        let told = told.lock().unwrap();
        let session = &told.iter().find(|(event, _)| event == "link://youtube").unwrap().1;
        assert!(serde_json::from_value::<Session>(session.clone()).unwrap().usable());
        assert!(!told.iter().any(|(event, payload)| event == "link://log" && payload.to_string().contains("secret")));
    }

    #[tokio::test]
    async fn an_account_already_here_stays() {
        let (hub, _) = paired("phone").await;
        let mut settings = hub.library.get_settings().await;
        pref_set(&mut settings, &["integrations", "listenbrainz", "token"], json!("mine"));
        hub.library.update_settings(settings).await.unwrap();
        assert_eq!(send(&hub, "secret", seal("secret", &given())).await.status, 200);
        assert_eq!(hub.library.get_settings().await.prefs["integrations"]["listenbrainz"]["token"], "mine");
    }

    #[tokio::test]
    async fn nobody_else_can_hand_over_accounts() {
        let (hub, told) = paired("phone").await;
        assert_eq!(send(&hub, "guess", seal("guess", &given())).await.status, 401);
        assert_eq!(send(&hub, "secret", seal("guess", &given())).await.status, 400);
        let (tv, heard) = paired("tv").await;
        assert_eq!(send(&tv, "secret", seal("secret", &given())).await.status, 403);
        for told in [told, heard] {
            assert!(!told.lock().unwrap().iter().any(|(event, _)| event == "link://youtube" || event == "settings://changed"));
        }
    }
}

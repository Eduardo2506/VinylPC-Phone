// typed access to AppSettings and its shared prefs json, so saved settings keep the same shape they always had

use crate::gfx::BlurQuality;
use vinyl_core::library::AppSettings;
use serde_json::{json, Value};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Category {
    AudioLab,
    Playback,
    NowPlaying,
    Ambience,
    Behavior,
    Appearance,
    Storage,
    Devices,
    Integrations,
    Modules,
    Profiles,
    Local,
    Advanced,
    Experimental,
    About,
}

impl Category {
    pub(crate) const ALL: [Category; 15] = [
        Category::AudioLab,
        Category::Playback,
        Category::NowPlaying,
        Category::Ambience,
        Category::Behavior,
        Category::Appearance,
        Category::Integrations,
        Category::Modules,
        Category::Storage,
        Category::Devices,
        Category::Profiles,
        Category::Local,
        Category::Advanced,
        Category::Experimental,
        Category::About,
    ];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::AudioLab => "Audio Lab",
            Self::Playback => "Playback",
            Self::NowPlaying => "Now playing",
            Self::Ambience => "Ambience",
            Self::Behavior => "App behaviour",
            Self::Appearance => "Customisation",
            Self::Storage => "Storage",
            Self::Devices => "Device integration",
            Self::Integrations => "Integrations",
            Self::Modules => "Modules",
            Self::Profiles => "Profiles",
            Self::Local => "Local music",
            Self::Advanced => "Advanced",
            Self::Experimental => "Experimental",
            Self::About => "About Vinyl",
        }
    }

    pub(crate) fn icon(self) -> &'static str {
        match self {
            Self::AudioLab => "volume",
            Self::Playback => "play",
            Self::NowPlaying => "lyrics",
            Self::Ambience => "glow",
            Self::Behavior => "pointer",
            Self::Appearance => "sparkles",
            Self::Storage => "download",
            Self::Devices => "swap",
            Self::Integrations => "share",
            Self::Modules => "flask",
            Self::Profiles => "artist",
            Self::Local => "music",
            Self::Advanced => "settings",
            Self::Experimental => "flask",
            Self::About => "vinyl",
        }
    }

    pub(crate) fn from_str(s: &str) -> Option<Self> {
        match s {
            "audiolab" | "audio" => Some(Self::AudioLab),
            "playback" => Some(Self::Playback),
            "nowplaying" | "lyrics" => Some(Self::NowPlaying),
            "ambience" | "light" => Some(Self::Ambience),
            "behavior" | "behaviour" => Some(Self::Behavior),
            "appearance" | "customisation" => Some(Self::Appearance),
            "storage" => Some(Self::Storage),
            "devices" | "link" => Some(Self::Devices),
            "integrations" | "discord" | "scrobble" | "lastfm" => Some(Self::Integrations),
            "modules" | "module" => Some(Self::Modules),
            "profiles" | "profile" => Some(Self::Profiles),
            "local" => Some(Self::Local),
            "advanced" => Some(Self::Advanced),
            "experimental" | "exp" | "labs" => Some(Self::Experimental),
            "about" => Some(Self::About),
            _ => None,
        }
    }
}

pub(crate) struct SearchEntry {
    pub title: &'static str,
    pub keywords: &'static str,
    pub cat: Category,
    pub sub: Option<&'static str>,
}

pub(crate) const SEARCH_INDEX: &[SearchEntry] = &[
    SearchEntry { title: "Equalizer", keywords: "eq bands presets preamp", cat: Category::AudioLab, sub: Some("eq") },
    SearchEntry { title: "Sound mixer", keywords: "mixer buses console compressor limiter delay chorus saturation gate sends mezclador consola canales eco", cat: Category::AudioLab, sub: Some("mixer") },
    SearchEntry { title: "3D simulation", keywords: "3d room stage spatial surround sound simulacion sala", cat: Category::AudioLab, sub: Some("stage") },
    SearchEntry { title: "Effects", keywords: "reverb 8d pitch tone semitones hall spatial loudness mono speed volume limit presets", cat: Category::AudioLab, sub: Some("effects") },
    SearchEntry { title: "Headphones", keywords: "autoeq profile earbuds model correction", cat: Category::AudioLab, sub: Some("headphones") },
    SearchEntry { title: "Audio Quality", keywords: "bitrate auto high low stream", cat: Category::AudioLab, sub: Some("quality") },
    SearchEntry { title: "Even out songs", keywords: "normalize loudness volume", cat: Category::Playback, sub: None },
    SearchEntry { title: "Pause when muted", keywords: "mute pause", cat: Category::Playback, sub: None },
    SearchEntry { title: "Save last state", keywords: "remember queue restart", cat: Category::Playback, sub: None },
    SearchEntry { title: "Keep shuffle on", keywords: "persistent shuffle", cat: Category::Playback, sub: None },
    SearchEntry { title: "Skip silence", keywords: "trim quiet", cat: Category::Playback, sub: None },
    SearchEntry { title: "Autoplay", keywords: "endless radio infinite continue", cat: Category::Playback, sub: None },
    SearchEntry { title: "Crossfade", keywords: "transition gapless fade blend mix crossmix dj beat tempo mezcla ritmo audio lab", cat: Category::AudioLab, sub: Some("transition") },
    SearchEntry { title: "Lyrics source", keywords: "provider auto apple musixmatch lrclib", cat: Category::NowPlaying, sub: None },
    SearchEntry { title: "Player style", keywords: "turntable vinyl record disc tocadiscos disco square cover edge full player look lyrics fade estilo del reproductor cuadrado de borde a borde", cat: Category::NowPlaying, sub: None },
    SearchEntry { title: "YouTube Music", keywords: "google account sign in login sync likes playlists cuenta iniciar sesion", cat: Category::Integrations, sub: Some("youtube") },
    SearchEntry { title: "Discord", keywords: "rich presence status rpc", cat: Category::Integrations, sub: Some("discord") },
    SearchEntry { title: "Last.fm", keywords: "scrobble lastfm audioscrobbler", cat: Category::Integrations, sub: Some("lastfm") },
    SearchEntry { title: "ListenBrainz", keywords: "scrobble listenbrainz", cat: Category::Integrations, sub: Some("listenbrainz") },
    SearchEntry { title: "Modules", keywords: "addon plugin extension source lyrics", cat: Category::Modules, sub: None },
    SearchEntry { title: "Profiles", keywords: "account people passcode password lock switch", cat: Category::Profiles, sub: None },
    SearchEntry { title: "Updates", keywords: "update version github release", cat: Category::Advanced, sub: None },
    SearchEntry { title: "Lyrics text size", keywords: "scale size font", cat: Category::NowPlaying, sub: None },
    SearchEntry { title: "Romanise lyrics", keywords: "romaji korean hangul pinyin", cat: Category::NowPlaying, sub: None },
    SearchEntry { title: "Readings in Hangul (Japanese, Chinese)", keywords: "korean hangul pronunciation japanese chinese 한글 발음", cat: Category::NowPlaying, sub: None },
    SearchEntry { title: "Apple Music animated covers", keywords: "animated covers apple music tidal motion canvas moving background mirror", cat: Category::NowPlaying, sub: None },
    SearchEntry { title: "High quality animated covers", keywords: "sharpest best quality hd animated covers motion canvas", cat: Category::NowPlaying, sub: None },
    SearchEntry { title: "YouTube video background", keywords: "youtube video music video cover mv", cat: Category::NowPlaying, sub: None },
    SearchEntry { title: "Distance blur", keywords: "lyrics blur", cat: Category::NowPlaying, sub: None },
    SearchEntry { title: "High quality bloom", keywords: "glow bloom lyrics", cat: Category::NowPlaying, sub: None },
    SearchEntry { title: "Data saver", keywords: "bandwidth low", cat: Category::Behavior, sub: None },
    SearchEntry { title: "Language", keywords: "language idioma langue sistema korean english spanish french portuguese 한국어 언어 español français português", cat: Category::Behavior, sub: None },
    SearchEntry { title: "Background restriction", keywords: "background ram memory battery sleep light low power", cat: Category::Behavior, sub: None },
    SearchEntry { title: "Hide explicit songs", keywords: "explicit filter home", cat: Category::Behavior, sub: None },
    #[cfg(target_os = "linux")]
    SearchEntry { title: "Keep playing in tray when closed", keywords: "tray close background minimize indicator", cat: Category::Behavior, sub: None },
    #[cfg(target_os = "linux")]
    SearchEntry { title: "Show playback buttons in top bar", keywords: "tray panel gnome top bar pill buttons controls", cat: Category::Behavior, sub: None },
    //some olaceholder for corner sadius
    SearchEntry { title: "Cover rounding", keywords: "corner radius artwork", cat: Category::Appearance, sub: None },
    SearchEntry { title: "Auto-advance Home hero", keywords: "hero carousel", cat: Category::Appearance, sub: None },
    SearchEntry { title: "Animated ambient backdrop", keywords: "background colors", cat: Category::Appearance, sub: None },
    SearchEntry { title: "Blur", keywords: "glass frosted", cat: Category::Appearance, sub: None },
    SearchEntry { title: "Blur quality", keywords: "blur ultra low high gpu smooth blocky", cat: Category::Appearance, sub: None },
    SearchEntry { title: "Animations", keywords: "motion springs", cat: Category::Appearance, sub: None },
    SearchEntry { title: "Download liked songs automatically", keywords: "offline auto download favorites", cat: Category::Storage, sub: None },
    SearchEntry { title: "Light around the screen", keywords: "ambient ambience glow edge desktop led luz ambiente bordes", cat: Category::Ambience, sub: None },
    SearchEntry { title: "Floating lyrics over other windows", keywords: "mini player overlay always on top", cat: Category::NowPlaying, sub: None },
    SearchEntry { title: "Automatic backup", keywords: "cloud google drive onedrive dropbox restore copy nube copia", cat: Category::Storage, sub: None },
    SearchEntry { title: "Share Vinyl", keywords: "about invite friends whatsapp discord link version license compartir", cat: Category::About, sub: None },
    SearchEntry { title: "Storage & backups", keywords: "cache export import json", cat: Category::Storage, sub: None },
    SearchEntry { title: "Device integration", keywords: "phone pair remote sync", cat: Category::Devices, sub: None },
    SearchEntry { title: "Local music folders", keywords: "flac mp3 m4a local", cat: Category::Local, sub: None },
    SearchEntry { title: "Use my source order", keywords: "lyrics provider order priority custom sort override", cat: Category::Advanced, sub: None },
    SearchEntry { title: "First-user onboarding", keywords: "welcome setup intro wizard", cat: Category::Experimental, sub: None },
];

pub(crate) fn pref_bool(settings: &AppSettings, path: &[&str], default: bool) -> bool {
    dig(&settings.prefs, path).and_then(Value::as_bool).unwrap_or(default)
}

pub(crate) fn pref_f32(settings: &AppSettings, path: &[&str], default: f32) -> f32 {
    dig(&settings.prefs, path).and_then(Value::as_f64).map(|v| v as f32).unwrap_or(default)
}

pub(crate) fn pref_str<'a>(settings: &'a AppSettings, path: &[&str], default: &'a str) -> &'a str {
    dig(&settings.prefs, path).and_then(Value::as_str).unwrap_or(default)
}

pub(crate) fn set_pref(settings: &mut AppSettings, path: &[&str], val: Value) {
    if !settings.prefs.is_object() {
        settings.prefs = json!({});
    }
    let mut cur = &mut settings.prefs;
    for &key in &path[..path.len().saturating_sub(1)] {
        if !cur.get(key).is_some_and(Value::is_object) {
            cur[key] = json!({});
        }
        cur = &mut cur[key];
    }
    if let Some(&last) = path.last() {
        cur[last] = val;
    }
}

fn dig<'a>(root: &'a Value, path: &[&str]) -> Option<&'a Value> {
    let mut cur = root;
    for &key in path {
        cur = cur.get(key)?;
    }
    Some(cur)
}

// convenience getters for settings read every frame by Shell / Lyrics / Home
pub(crate) fn blur_enabled(s: &AppSettings) -> bool {
    pref_bool(s, &["appearance", "blur"], true)
}

pub(crate) fn element_blur_enabled(s: &AppSettings) -> bool {
    pref_bool(s, &["appearance", "elementBlur"], true)
}

// ultra low stays the default since it's what the intel macs can afford every frame
pub(crate) fn blur_quality(s: &AppSettings) -> BlurQuality {
    match pref_str(s, &["appearance", "blurQuality"], "ultraLow") {
        "high" => BlurQuality::High,
        "low" => BlurQuality::Low,
        _ => BlurQuality::UltraLow,
    }
}

pub(crate) fn animations_enabled(s: &AppSettings) -> bool {
    pref_bool(s, &["appearance", "animations"], true)
}

pub(crate) fn high_bloom_enabled(s: &AppSettings) -> bool {
    pref_bool(s, &["nowPlaying", "lyricsHighBloom"], s.lyrics_glow)
}

// japanese and chinese readings in hangul, on by default when the app speaks korean, the way the phone does it
pub(crate) fn hangul_readings(s: &AppSettings) -> bool {
    pref_bool(s, &["nowPlaying", "hangulReadings"], crate::i18n::korean())
}

// "system", "en", "ko", "es", "fr", "pt-BR"
pub(crate) fn language(s: &AppSettings) -> &str {
    pref_str(s, &["behavior", "language"], "system")
}

pub(crate) fn romanize_enabled(s: &AppSettings) -> bool {
    pref_bool(s, &["nowPlaying", "romanizeLyrics"], true)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PlayerStyle {
    Square,
    Edge,
    Turntable,
    Ipod,
    Poster,
    Timeline,
    Clock,
}

impl PlayerStyle {
    pub fn whole_window(self) -> bool {
        matches!(self, Self::Timeline | Self::Clock)
    }
}

pub(crate) fn player_style(s: &AppSettings) -> PlayerStyle {
    match pref_str(s, &["nowPlaying", "playerStyle"], "") {
        "turntable" => PlayerStyle::Turntable,
        "ipod" => PlayerStyle::Ipod,
        "poster" => PlayerStyle::Poster,
        "timeline" => PlayerStyle::Timeline,
        "clock" => PlayerStyle::Clock,
        _ if square_player(s) => PlayerStyle::Square,
        _ => PlayerStyle::Edge,
    }
}

pub(crate) fn set_player_style(s: &mut AppSettings, style: PlayerStyle) {
    let name = match style {
        PlayerStyle::Square => "square",
        PlayerStyle::Edge => "edge",
        PlayerStyle::Turntable => "turntable",
        PlayerStyle::Ipod => "ipod",
        PlayerStyle::Poster => "poster",
        PlayerStyle::Timeline => "timeline",
        PlayerStyle::Clock => "clock",
    };
    set_pref(s, &["nowPlaying", "squarePlayer"], json!(style != PlayerStyle::Edge));
    set_pref(s, &["nowPlaying", "playerStyle"], json!(name));
}

// the full player's cover as a square card with softly fading lyrics, hardcoded default unless toggled off
pub(crate) fn square_player(s: &AppSettings) -> bool {
    pref_bool(s, &["nowPlaying", "squarePlayer"], true)
}

// covers move unless they're switched off or data saver is on, the way the phone keeps them still to save data
pub(crate) fn animated_covers_enabled(s: &AppSettings) -> bool {
    pref_bool(s, &["nowPlaying", "animatedCovers"], true) && !pref_bool(s, &["behavior", "dataSaver"], false)
}

// sharpest animated cover quality is on by default unless turned off or data saver is active
pub(crate) fn canvas_high_quality(s: &AppSettings) -> bool {
    pref_bool(s, &["nowPlaying", "canvasBestQuality"], true) && !pref_bool(s, &["behavior", "dataSaver"], false)
}

// youtube music video playback in the player cover, toggled from the player sheet or settings
pub(crate) fn yt_video_enabled(s: &AppSettings) -> bool {
    pref_bool(s, &["nowPlaying", "ytVideoBackground"], false) && !pref_bool(s, &["behavior", "dataSaver"], false)
}

pub(crate) fn onboarding_completed(s: &AppSettings) -> bool {
    pref_bool(s, &["onboarding", "completed"], false)
}

pub(crate) fn profile_name(s: &AppSettings) -> String {
    let saved = pref_str(s, &["profile", "name"], "").trim();
    if !saved.is_empty() {
        return saved.to_string();
    }
    whoami::realname()
        .ok()
        .and_then(|n| n.split_whitespace().next().map(str::to_string))
        .unwrap_or_default()
}

pub(crate) fn profile_avatar_path(s: &AppSettings) -> Option<String> {
    let p = pref_str(s, &["profile", "avatarPath"], "").trim();
    if p.is_empty() { None } else { Some(p.to_string()) }
}

pub(crate) fn profile_card_number(s: &AppSettings) -> String {
    let saved = pref_str(s, &["profile", "cardNumber"], "").trim();
    if !saved.is_empty() {
        return saved.to_string();
    }
    let seed_name = profile_name(s);
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for b in seed_name.as_bytes() {
        hash ^= *b as u64;
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    let num = (hash % 89_999_999_999) + 10_000_000_000;
    format!("{num:011}")
}

fn format_date_from_unix_days(days: i64) -> String {
    // Howard Hinnant's Gregorian civil-from-days conversion
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    let year = y + if m <= 2 { 1 } else { 0 };
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let mon = MONTHS.get((m - 1).clamp(0, 11) as usize).copied().unwrap_or("Jan");
    format!("{mon} {d}, {year}")
}

pub(crate) fn profile_joined_label(s: &AppSettings) -> String {
    let saved = pref_str(s, &["profile", "joinedLabel"], "").trim();
    if !saved.is_empty() {
        return saved.to_string();
    }
    let days = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| (d.as_secs() / 86_400) as i64)
        .unwrap_or(0);
    format_date_from_unix_days(days)
}

pub(crate) fn ensure_profile_card_meta(s: &mut AppSettings) -> bool {
    let mut changed = false;
    if pref_str(s, &["profile", "cardNumber"], "").trim().is_empty() {
        let num = profile_card_number(s);
        set_pref(s, &["profile", "cardNumber"], json!(num));
        changed = true;
    }
    if pref_str(s, &["profile", "joinedLabel"], "").trim().is_empty() {
        let joined = profile_joined_label(s);
        set_pref(s, &["profile", "joinedLabel"], json!(joined));
        changed = true;
    }
    changed
}

pub(crate) fn high_quality_stream(s: &AppSettings) -> bool {
    if pref_bool(s, &["behavior", "dataSaver"], false) {
        return false;
    }
    s.audio_quality != "low" && s.high_quality_audio
}

pub(crate) fn autoplay_enabled(s: &AppSettings) -> bool {
    pref_bool(s, &["playback", "autoplay"], true)
}

// the canvas also moves behind the player as its background, not only in the cover's square
pub(crate) fn canvas_background_enabled(s: &AppSettings) -> bool {
    pref_bool(s, &["nowPlaying", "canvasBackground"], true)
}

#[cfg(any(target_os = "linux", windows))]
pub(crate) fn close_to_tray_enabled(s: &AppSettings) -> bool {
    pref_bool(s, &["behavior", "closeToTray"], true)
}

#[cfg(target_os = "linux")]
pub(crate) fn top_bar_controls_enabled(s: &AppSettings) -> bool {
    pref_bool(s, &["behavior", "topBarControls"], false)
}

pub(crate) fn auto_update_check(s: &AppSettings) -> bool {
    pref_bool(s, &["updates", "autoCheck"], true)
}

// frees gpu and memory while the window sits hidden or unfocused in the background
pub(crate) fn background_restriction_enabled(s: &AppSettings) -> bool {
    pref_bool(s, &["behavior", "backgroundRestriction"], true)
}

pub(crate) fn search_matches(query: &str) -> Vec<&'static SearchEntry> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return Vec::new();
    }
    SEARCH_INDEX
        .iter()
        .filter(|e| {
            let translated = |s: &str| crate::i18n::tr_exact(s).is_some_and(|t| t.to_lowercase().contains(&q));
            let ko = |s: &str| crate::i18n::ko(s).is_some_and(|k| k.contains(&q));
            e.title.to_lowercase().contains(&q) || e.keywords.to_lowercase().contains(&q) || e.cat.label().to_lowercase().contains(&q) || translated(e.title) || translated(e.cat.label()) || ko(e.title) || ko(e.cat.label())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_default_preserves_explicit_languages_and_player_style() {
        let mut s = AppSettings::default();
        assert_eq!(language(&s), "system");
        assert!(square_player(&s));
        set_pref(&mut s, &["nowPlaying", "squarePlayer"], json!(false));
        for code in ["es", "en", "ko", "fr", "pt-BR", "system"] {
            set_pref(&mut s, &["behavior", "language"], json!(code));
            assert_eq!(language(&s), code);
            assert!(!square_player(&s));
        }
        assert!(search_matches("cuadrado").iter().any(|e| e.title == "Player style"));
        assert!(search_matches("idioma").iter().any(|e| e.title == "Language"));
    }

    #[test]
    fn search_finds_settings_across_categories() {
        assert!(search_matches("equalizer").iter().any(|e| e.cat == Category::AudioLab));
        assert!(search_matches("phone").iter().any(|e| e.cat == Category::Devices));
        assert!(search_matches("bloom").iter().any(|e| e.cat == Category::NowPlaying));
        assert!(search_matches("onboarding").iter().any(|e| e.cat == Category::Experimental));
        assert!(search_matches("descriptions").is_empty());
        assert!(search_matches("한글").iter().any(|e| e.cat == Category::NowPlaying));
    }

    #[test]
    fn profile_card_metadata_initializes_and_formats_dates() {
        assert_eq!(format_date_from_unix_days(0), "Jan 1, 1970");
        assert_eq!(format_date_from_unix_days(20_426), "Dec 4, 2025");
        let mut s = AppSettings::default();
        set_pref(&mut s, &["profile", "name"], json!("Kuldip"));
        assert!(ensure_profile_card_meta(&mut s));
        let num = profile_card_number(&s);
        assert_eq!(num.len(), 11);
        assert!(num.chars().all(|c| c.is_ascii_digit()));
        assert!(!ensure_profile_card_meta(&mut s));
    }

    #[test]
    fn each_player_style_is_remembered() {
        let mut s = AppSettings::default();
        assert_eq!(player_style(&s), PlayerStyle::Square);
        for style in [PlayerStyle::Turntable, PlayerStyle::Edge, PlayerStyle::Turntable, PlayerStyle::Square] {
            set_player_style(&mut s, style);
            assert_eq!(player_style(&s), style);
        }
    }

    #[test]
    fn square_player_defaults_to_true_even_with_legacy_edge_pref() {
        let mut s = AppSettings::default();
        assert!(square_player(&s));
        set_pref(&mut s, &["nowPlaying", "playerStyle"], json!("edge"));
        assert!(square_player(&s));
        set_pref(&mut s, &["nowPlaying", "squarePlayer"], json!(false));
        assert!(!square_player(&s));
    }
}

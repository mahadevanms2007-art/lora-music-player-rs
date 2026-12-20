use std::collections::HashSet;
use std::sync::OnceLock;

use regex::Regex;
use serde_json::Value;

use super::types::{NewRelease, Track};

const DEFAULT_ARTIST: &str = "YouTube Music";
const DEFAULT_TITLE: &str = "Unknown Track";
const DEFAULT_RELEASE_TITLE: &str = "New Release";
const DEFAULT_RELEASE_TYPE: &str = "Single";

fn thumb_size_regex() -> Option<&'static Regex> {
    static RE: OnceLock<Option<Regex>> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"=w\d+-h\d+.*$").ok())
        .as_ref()
}

pub fn safe_id(raw: &str) -> String {
    let source = if raw.is_empty() { "track" } else { raw };
    let cleaned: String = source
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .take(80)
        .collect();
    if cleaned.is_empty() {
        "track".to_string()
    } else {
        cleaned
    }
}

pub fn sanitize_id(raw: &str) -> String {
    raw.chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .collect()
}

pub fn parse_duration_sec(raw: &str) -> u64 {
    let parts: Vec<&str> = raw
        .trim()
        .split(':')
        .filter(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
        .collect();
    match parts.as_slice() {
        [mins, secs] => {
            let m = mins.parse::<u64>().unwrap_or(0);
            let s = secs.parse::<u64>().unwrap_or(0);
            m.saturating_mul(60).saturating_add(s)
        }
        [hours, mins, secs] => {
            let h = hours.parse::<u64>().unwrap_or(0);
            let m = mins.parse::<u64>().unwrap_or(0);
            let s = secs.parse::<u64>().unwrap_or(0);
            h.saturating_mul(3600)
                .saturating_add(m.saturating_mul(60))
                .saturating_add(s)
        }
        _ => 0,
    }
}

pub fn is_duration_text(text: &str) -> bool {
    let trimmed = text.trim();
    let parts: Vec<&str> = trimmed.split(':').collect();
    if parts.len() != 2 && parts.len() != 3 {
        return false;
    }
    parts
        .iter()
        .enumerate()
        .all(|(idx, p)| {
            !p.is_empty()
                && p.bytes().all(|b| b.is_ascii_digit())
                && (idx == 0 || p.len() == 2)
        })
}

pub fn normalize_cover_url(raw: &str, fallback_vid: &str) -> String {
    let trimmed = raw.trim();
    let mut url = if trimmed.starts_with("//") {
        format!("https:{trimmed}")
    } else {
        trimmed.to_string()
    };

    if (url.contains("googleusercontent.com") || url.contains("ggpht.com")) && url.contains("=w") {
        if let Some(re) = thumb_size_regex() {
            url = re.replace(&url, "=w544-h544-l90-rj").into_owned();
        }
    }

    if url.is_empty() && !fallback_vid.is_empty() {
        return format!("https://i.ytimg.com/vi/{fallback_vid}/hqdefault.jpg");
    }
    url
}

fn fallback_cover(vid: &str) -> String {
    if vid.is_empty() {
        String::new()
    } else {
        format!("https://i.ytimg.com/vi/{vid}/hqdefault.jpg")
    }
}

fn join_runs(node: &Value) -> String {
    if let Some(simple) = node.get("simpleText").and_then(Value::as_str) {
        return simple.trim().to_string();
    }
    let Some(runs) = node.get("runs").and_then(Value::as_array) else {
        return String::new();
    };
    let mut out = String::new();
    for run in runs {
        if let Some(text) = run.get("text").and_then(Value::as_str) {
            out.push_str(text);
        }
    }
    out.trim().to_string()
}

fn pick_best_thumb_url(thumbs: &Value) -> Option<&str> {
    let arr = thumbs.as_array()?;
    let mut best_url: Option<&str> = None;
    let mut best_width: u64 = 0;
    for entry in arr {
        let Some(url) = entry.get("url").and_then(Value::as_str) else {
            continue;
        };
        if url.trim().is_empty() {
            continue;
        }
        let width = entry.get("width").and_then(Value::as_u64).unwrap_or(0);
        if best_url.is_none() || width >= best_width {
            best_url = Some(url);
            best_width = width;
        }
    }
    best_url
}

fn extract_raw_cover_url(item: &Value) -> Option<&str> {
    let candidates = [
        item.pointer("/thumbnail/musicThumbnailRenderer/thumbnail/thumbnails"),
        item.pointer("/thumbnailRenderer/musicThumbnailRenderer/thumbnail/thumbnails"),
        item.pointer("/thumbnail/thumbnails"),
        item.get("thumbnails"),
    ];
    for candidate in candidates.into_iter().flatten() {
        if let Some(url) = pick_best_thumb_url(candidate) {
            return Some(url);
        }
    }
    None
}

fn extract_cover(item: &Value, fallback_vid: &str) -> String {
    let raw = extract_raw_cover_url(item).unwrap_or("");
    normalize_cover_url(raw, fallback_vid)
}

fn extract_page_type(node: &Value) -> Option<&str> {
    node.pointer(
        "/navigationEndpoint/browseEndpoint/browseEndpointContextSupportedConfigs/browseEndpointContextMusicConfig/pageType",
    )
    .and_then(Value::as_str)
}

fn is_bullet_separator(text: &str) -> bool {
    let t = text.trim();
    t == "•" || t == "·" || t == "|"
}

fn is_connector_text(text: &str) -> bool {
    let low = text.trim().to_ascii_lowercase();
    matches!(low.as_str(), "" | "," | "&" | "and" | "feat." | "ft." | "x")
}

fn is_release_or_media_type(text: &str) -> Option<&'static str> {
    match text.trim().to_ascii_lowercase().as_str() {
        "song" => Some("Song"),
        "video" => Some("Video"),
        "episode" => Some("Episode"),
        "single" => Some("Single"),
        "album" => Some("Album"),
        "ep" => Some("EP"),
        "playlist" => Some("Playlist"),
        "artist" => Some("Artist"),
        "compilation" => Some("Compilation"),
        "audiobook" => Some("Audiobook"),
        "podcast" => Some("Podcast"),
        _ => None,
    }
}

fn is_year_text(text: &str) -> bool {
    let t = text.trim();
    t.len() == 4
        && t.bytes().all(|b| b.is_ascii_digit())
        && t.parse::<u32>()
            .map(|y| (1900..=2100).contains(&y))
            .unwrap_or(false)
}

fn is_stats_text(text: &str) -> bool {
    let low = text.trim().to_ascii_lowercase();
    if low.is_empty() {
        return false;
    }
    let looks_numeric = low.bytes().next().is_some_and(|b| b.is_ascii_digit())
        || low.starts_with("no ");
    if !looks_numeric {
        return false;
    }
    low.ends_with(" plays")
        || low.ends_with(" play")
        || low.ends_with(" views")
        || low.ends_with(" view")
        || low.ends_with(" likes")
        || low.ends_with(" like")
        || low.ends_with(" subscribers")
        || low.ends_with(" subscriber")
        || low.ends_with(" monthly listeners")
        || low.ends_with(" monthly audience")
        || low.ends_with(" songs")
        || low.ends_with(" song")
        || low.ends_with(" tracks")
        || low.ends_with(" track")
}

fn split_runs_by_bullet<'a>(runs: &'a [Value]) -> Vec<Vec<&'a Value>> {
    let mut segments: Vec<Vec<&'a Value>> = Vec::new();
    let mut current: Vec<&'a Value> = Vec::new();
    for run in runs {
        let text = run.get("text").and_then(Value::as_str).unwrap_or("");
        if is_bullet_separator(text) {
            if !current.is_empty() {
                segments.push(std::mem::take(&mut current));
            }
        } else {
            current.push(run);
        }
    }
    if !current.is_empty() {
        segments.push(current);
    }
    segments
}

fn segment_text(segment: &[&Value]) -> String {
    let mut out = String::new();
    for run in segment {
        if let Some(t) = run.get("text").and_then(Value::as_str) {
            out.push_str(t);
        }
    }
    out.trim().to_string()
}

#[derive(Default)]
struct ParsedMetadata {
    artists: Vec<String>,
    album: String,
    duration_sec: u64,
    release_type: Option<String>,
    year: String,
}

fn parse_metadata_segments(run_lists: &[&Vec<Value>], is_album_context: bool) -> ParsedMetadata {
    let mut meta = ParsedMetadata::default();
    let mut untyped_candidates: Vec<String> = Vec::new();
    let mut saw_typed_artist = false;

    for runs in run_lists {
        for segment in split_runs_by_bullet(runs) {
            let full_text = segment_text(&segment);
            if full_text.is_empty() {
                continue;
            }
            if meta.duration_sec == 0 && is_duration_text(&full_text) {
                meta.duration_sec = parse_duration_sec(&full_text);
                continue;
            }
            if let Some(kind) = is_release_or_media_type(&full_text) {
                if meta.release_type.is_none()
                    && matches!(kind, "Album" | "Single" | "EP" | "Compilation")
                {
                    meta.release_type = Some(kind.to_string());
                }
                continue;
            }
            if is_year_text(&full_text) {
                if meta.year.is_empty() {
                    meta.year = full_text;
                }
                continue;
            }
            if is_stats_text(&full_text) {
                continue;
            }

            let mut seg_has_artist = false;
            let mut seg_has_album = false;
            for run in &segment {
                let text = run
                    .get("text")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim();
                if text.is_empty() || is_connector_text(text) {
                    continue;
                }
                match extract_page_type(run) {
                    Some("MUSIC_PAGE_TYPE_ARTIST") => {
                        seg_has_artist = true;
                        saw_typed_artist = true;
                        if !meta.artists.iter().any(|a| a == text) {
                            meta.artists.push(text.to_string());
                        }
                    }
                    Some("MUSIC_PAGE_TYPE_ALBUM") => {
                        seg_has_album = true;
                        if meta.album.is_empty() {
                            meta.album = text.to_string();
                        }
                    }
                    _ => {}
                }
            }

            if !seg_has_artist && !seg_has_album {
                untyped_candidates.push(full_text);
            }
        }
    }

    if is_album_context {
        if !saw_typed_artist {
            if let Some(first) = untyped_candidates.first() {
                meta.artists.push(first.clone());
            }
        }
    } else {
        let mut iter = untyped_candidates.into_iter();
        if !saw_typed_artist {
            if let Some(first) = iter.next() {
                meta.artists.push(first);
            }
        }
        if meta.album.is_empty() {
            if let Some(second) = iter.next() {
                meta.album = second;
            }
        }
    }

    meta
}

fn extract_video_id_from_list_item(item: &Value) -> Option<String> {
    let direct_paths = [
        "/playlistItemData/videoId",
        "/overlay/musicItemThumbnailOverlayRenderer/content/musicPlayButtonRenderer/playNavigationEndpoint/watchEndpoint/videoId",
        "/navigationEndpoint/watchEndpoint/videoId",
        "/flexColumns/0/musicResponsiveListItemFlexColumnRenderer/text/runs/0/navigationEndpoint/watchEndpoint/videoId",
    ];
    for path in direct_paths {
        if let Some(vid) = item.pointer(path).and_then(Value::as_str) {
            if !vid.trim().is_empty() {
                return Some(vid.trim().to_string());
            }
        }
    }
    if let Some(menu_items) = item
        .pointer("/menu/menuRenderer/items")
        .and_then(Value::as_array)
    {
        for mi in menu_items {
            if let Some(vid) = mi
                .pointer("/menuNavigationItemRenderer/navigationEndpoint/watchEndpoint/videoId")
                .and_then(Value::as_str)
            {
                if !vid.trim().is_empty() {
                    return Some(vid.trim().to_string());
                }
            }
        }
    }
    None
}

fn extract_browse_id_from_two_row(item: &Value) -> Option<String> {
    let bid = item
        .pointer("/navigationEndpoint/browseEndpoint/browseId")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())?;
    if let Some(page_type) = extract_page_type(item) {
        if matches!(
            page_type,
            "MUSIC_PAGE_TYPE_ARTIST" | "MUSIC_PAGE_TYPE_USER_CHANNEL"
        ) {
            return None;
        }
    }
    Some(bid.to_string())
}

fn extract_browse_id_from_list_item(item: &Value) -> Option<String> {
    let direct_paths = [
        "/navigationEndpoint/browseEndpoint/browseId",
        "/flexColumns/0/musicResponsiveListItemFlexColumnRenderer/text/runs/0/navigationEndpoint/browseEndpoint/browseId",
        "/overlay/musicItemThumbnailOverlayRenderer/content/musicPlayButtonRenderer/playNavigationEndpoint/watchPlaylistEndpoint/playlistId",
    ];
    for path in direct_paths {
        if let Some(bid) = item.pointer(path).and_then(Value::as_str) {
            let trimmed = bid.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    None
}

pub fn parse_music_responsive_list_item_song(item: &Value, apply_ytimg_fallback: bool) -> Option<Track> {
    let vid = extract_video_id_from_list_item(item)?;
    let flex_cols = item.get("flexColumns").and_then(Value::as_array);
    let title = flex_cols
        .and_then(|cols| cols.first())
        .and_then(|c| c.pointer("/musicResponsiveListItemFlexColumnRenderer/text"))
        .map(join_runs)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| DEFAULT_TITLE.to_string());

    let mut run_lists: Vec<&Vec<Value>> = Vec::new();
    if let Some(cols) = flex_cols {
        for col in cols.iter().skip(1) {
            if let Some(runs) = col
                .pointer("/musicResponsiveListItemFlexColumnRenderer/text/runs")
                .and_then(Value::as_array)
            {
                run_lists.push(runs);
            }
        }
    }
    if let Some(fixed_cols) = item.get("fixedColumns").and_then(Value::as_array) {
        for col in fixed_cols {
            if let Some(runs) = col
                .pointer("/musicResponsiveListItemFixedColumnRenderer/text/runs")
                .and_then(Value::as_array)
            {
                run_lists.push(runs);
            }
        }
    }

    let mut meta = parse_metadata_segments(&run_lists, false);
    if meta.duration_sec == 0 {
        if let Some(simple_dur) = item
            .pointer("/fixedColumns/0/musicResponsiveListItemFixedColumnRenderer/text/simpleText")
            .and_then(Value::as_str)
        {
            meta.duration_sec = parse_duration_sec(simple_dur);
        }
    }

    let cover_url = if apply_ytimg_fallback {
        extract_cover(item, &vid)
    } else {
        extract_cover(item, "")
    };
    let artist = if meta.artists.is_empty() {
        DEFAULT_ARTIST.to_string()
    } else {
        meta.artists.join(", ")
    };

    Some(Track {
        id: format!("ytm-{vid}"),
        source: "ytm".to_string(),
        video_id: vid,
        title,
        artist,
        album: meta.album,
        duration_sec: meta.duration_sec,
        cover_url,
    })
}

pub fn parse_music_two_row_item_song(item: &Value) -> Option<Track> {
    let vid = item
        .pointer("/navigationEndpoint/watchEndpoint/videoId")
        .or_else(|| {
            item.pointer(
                "/thumbnailOverlay/musicItemThumbnailOverlayRenderer/content/musicPlayButtonRenderer/playNavigationEndpoint/watchEndpoint/videoId",
            )
        })
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())?
        .to_string();

    let title = item
        .get("title")
        .map(join_runs)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| DEFAULT_TITLE.to_string());

    let mut run_lists: Vec<&Vec<Value>> = Vec::new();
    if let Some(runs) = item.pointer("/subtitle/runs").and_then(Value::as_array) {
        run_lists.push(runs);
    }
    let meta = parse_metadata_segments(&run_lists, false);
    let artist = if meta.artists.is_empty() {
        DEFAULT_ARTIST.to_string()
    } else {
        meta.artists.join(", ")
    };

    Some(Track {
        id: format!("ytm-{vid}"),
        source: "ytm".to_string(),
        video_id: vid.clone(),
        title,
        artist,
        album: meta.album,
        duration_sec: meta.duration_sec,
        cover_url: extract_cover(item, &vid),
    })
}

pub fn parse_playlist_panel_video_song(item: &Value) -> Option<Track> {
    let vid = item
        .get("videoId")
        .or_else(|| item.pointer("/navigationEndpoint/watchEndpoint/videoId"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())?
        .to_string();

    let title = item
        .get("title")
        .map(join_runs)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| DEFAULT_TITLE.to_string());

    let mut run_lists: Vec<&Vec<Value>> = Vec::new();
    if let Some(runs) = item
        .pointer("/longBylineText/runs")
        .and_then(Value::as_array)
    {
        run_lists.push(runs);
    } else if let Some(runs) = item
        .pointer("/shortBylineText/runs")
        .and_then(Value::as_array)
    {
        run_lists.push(runs);
    }
    let meta = parse_metadata_segments(&run_lists, false);

    let duration_sec = item
        .get("lengthText")
        .map(join_runs)
        .map(|s| parse_duration_sec(&s))
        .filter(|&d| d > 0)
        .unwrap_or(meta.duration_sec);

    let artist = if meta.artists.is_empty() {
        item.get("shortBylineText")
            .map(join_runs)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| DEFAULT_ARTIST.to_string())
    } else {
        meta.artists.join(", ")
    };

    Some(Track {
        id: format!("ytm-{vid}"),
        source: "ytm".to_string(),
        video_id: vid.clone(),
        title,
        artist,
        album: meta.album,
        duration_sec,
        cover_url: extract_cover(item, &vid),
    })
}

pub fn parse_two_row_album(item: &Value, fallback_artist: &str) -> Option<NewRelease> {
    let browse_id = extract_browse_id_from_two_row(item)?;
    let title = item
        .get("title")
        .map(join_runs)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| DEFAULT_RELEASE_TITLE.to_string());

    let mut run_lists: Vec<&Vec<Value>> = Vec::new();
    if let Some(runs) = item.pointer("/subtitle/runs").and_then(Value::as_array) {
        run_lists.push(runs);
    }
    let meta = parse_metadata_segments(&run_lists, true);
    let artist = if !meta.artists.is_empty() {
        meta.artists.join(", ")
    } else if !fallback_artist.trim().is_empty() {
        fallback_artist.trim().to_string()
    } else {
        DEFAULT_ARTIST.to_string()
    };

    Some(NewRelease {
        id: format!("ytm-alb-{browse_id}"),
        browse_id,
        release_type: meta
            .release_type
            .unwrap_or_else(|| DEFAULT_RELEASE_TYPE.to_string()),
        title,
        artist,
        year: meta.year,
        cover_url: extract_cover(item, ""),
    })
}

pub fn parse_list_item_album(item: &Value, fallback_artist: &str) -> Option<NewRelease> {
    let browse_id = extract_browse_id_from_list_item(item)?;
    let flex_cols = item.get("flexColumns").and_then(Value::as_array);
    let title = flex_cols
        .and_then(|cols| cols.first())
        .and_then(|c| c.pointer("/musicResponsiveListItemFlexColumnRenderer/text"))
        .map(join_runs)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| DEFAULT_RELEASE_TITLE.to_string());

    let mut run_lists: Vec<&Vec<Value>> = Vec::new();
    if let Some(cols) = flex_cols {
        for col in cols.iter().skip(1) {
            if let Some(runs) = col
                .pointer("/musicResponsiveListItemFlexColumnRenderer/text/runs")
                .and_then(Value::as_array)
            {
                run_lists.push(runs);
            }
        }
    }
    let meta = parse_metadata_segments(&run_lists, true);
    let artist = if !meta.artists.is_empty() {
        meta.artists.join(", ")
    } else if !fallback_artist.trim().is_empty() {
        fallback_artist.trim().to_string()
    } else {
        DEFAULT_ARTIST.to_string()
    };

    Some(NewRelease {
        id: format!("ytm-alb-{browse_id}"),
        browse_id,
        release_type: meta
            .release_type
            .unwrap_or_else(|| DEFAULT_RELEASE_TYPE.to_string()),
        title,
        artist,
        year: meta.year,
        cover_url: extract_cover(item, ""),
    })
}

fn shelf_header_title(shelf: &Value) -> String {
    let paths = [
        "/header/musicCarouselShelfBasicHeaderRenderer/title",
        "/header/musicShelfBasicHeaderRenderer/title",
        "/header/gridHeaderRenderer/title",
        "/title",
    ];
    for path in paths {
        if let Some(node) = shelf.pointer(path) {
            let text = join_runs(node);
            if !text.is_empty() {
                return text;
            }
        }
    }
    String::new()
}

fn collect_songs_recursive(
    node: &Value,
    out: &mut Vec<Track>,
    seen: &mut HashSet<String>,
    exclude_vid: Option<&str>,
    apply_ytimg_fallback: bool,
    limit: usize,
) {
    if out.len() >= limit {
        return;
    }
    match node {
        Value::Array(arr) => {
            for elem in arr {
                collect_songs_recursive(
                    elem,
                    out,
                    seen,
                    exclude_vid,
                    apply_ytimg_fallback,
                    limit,
                );
                if out.len() >= limit {
                    return;
                }
            }
        }
        Value::Object(map) => {
            let parsed = if let Some(item) = map.get("musicResponsiveListItemRenderer") {
                parse_music_responsive_list_item_song(item, apply_ytimg_fallback)
            } else if let Some(item) = map.get("playlistPanelVideoRenderer") {
                parse_playlist_panel_video_song(item)
            } else if let Some(item) = map.get("musicTwoRowItemRenderer") {
                parse_music_two_row_item_song(item)
            } else {
                None
            };

            if let Some(track) = parsed {
                let excluded = exclude_vid.is_some_and(|ex| ex == track.video_id);
                if !excluded && seen.insert(track.video_id.clone()) {
                    out.push(track);
                }
                return;
            }

            if map.contains_key("musicResponsiveListItemRenderer")
                || map.contains_key("playlistPanelVideoRenderer")
                || map.contains_key("musicTwoRowItemRenderer")
            {
                return;
            }

            for val in map.values() {
                if matches!(val, Value::Object(_) | Value::Array(_)) {
                    collect_songs_recursive(
                        val,
                        out,
                        seen,
                        exclude_vid,
                        apply_ytimg_fallback,
                        limit,
                    );
                    if out.len() >= limit {
                        return;
                    }
                }
            }
        }
        _ => {}
    }
}

pub fn extract_songs(resp: &Value, limit: usize) -> Vec<Track> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    collect_songs_recursive(resp, &mut out, &mut seen, None, true, limit);
    out
}

pub fn extract_radio_songs(resp: &Value, exclude_vid: &str, limit: usize) -> Vec<Track> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    collect_songs_recursive(resp, &mut out, &mut seen, Some(exclude_vid), true, limit);
    out
}

fn find_shelves_recursive<'a>(node: &'a Value, out: &mut Vec<(&'static str, &'a Value)>) {
    match node {
        Value::Array(arr) => {
            for elem in arr {
                find_shelves_recursive(elem, out);
            }
        }
        Value::Object(map) => {
            for key in [
                "musicCarouselShelfRenderer",
                "musicShelfRenderer",
                "musicPlaylistShelfRenderer",
                "gridRenderer",
            ] {
                if let Some(shelf) = map.get(key) {
                    out.push((key, shelf));
                }
            }
            for val in map.values() {
                if matches!(val, Value::Object(_) | Value::Array(_)) {
                    find_shelves_recursive(val, out);
                }
            }
        }
        _ => {}
    }
}

pub fn extract_chart_songs(resp: &Value, limit: usize) -> Vec<Track> {
    let mut shelves = Vec::new();
    find_shelves_recursive(resp, &mut shelves);

    let mut out = Vec::new();
    let mut seen = HashSet::new();

    for (_, shelf) in &shelves {
        let title_low = shelf_header_title(shelf).to_ascii_lowercase();
        if title_low.contains("song") {
            collect_songs_recursive(shelf, &mut out, &mut seen, None, true, limit);
            if out.len() >= limit {
                return out;
            }
        }
    }

    if out.is_empty() {
        collect_songs_recursive(resp, &mut out, &mut seen, None, true, limit);
    }
    out
}

fn collect_albums_recursive(
    node: &Value,
    fallback_artist: &str,
    out: &mut Vec<NewRelease>,
    seen: &mut HashSet<String>,
    limit: usize,
) {
    if out.len() >= limit {
        return;
    }
    match node {
        Value::Array(arr) => {
            for elem in arr {
                collect_albums_recursive(elem, fallback_artist, out, seen, limit);
                if out.len() >= limit {
                    return;
                }
            }
        }
        Value::Object(map) => {
            if let Some(item) = map.get("musicTwoRowItemRenderer") {
                if let Some(album) = parse_two_row_album(item, fallback_artist) {
                    if seen.insert(album.browse_id.clone()) {
                        out.push(album);
                    }
                }
                return;
            }
            if let Some(item) = map.get("musicResponsiveListItemRenderer") {
                if let Some(album) = parse_list_item_album(item, fallback_artist) {
                    if seen.insert(album.browse_id.clone()) {
                        out.push(album);
                    }
                }
                return;
            }
            for val in map.values() {
                if matches!(val, Value::Object(_) | Value::Array(_)) {
                    collect_albums_recursive(val, fallback_artist, out, seen, limit);
                    if out.len() >= limit {
                        return;
                    }
                }
            }
        }
        _ => {}
    }
}

pub fn extract_albums(resp: &Value, fallback_artist: &str, limit: usize) -> Vec<NewRelease> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    collect_albums_recursive(resp, fallback_artist, &mut out, &mut seen, limit);
    out
}

pub fn extract_explore_new_releases(resp: &Value, limit: usize) -> Vec<NewRelease> {
    let mut shelves = Vec::new();
    find_shelves_recursive(resp, &mut shelves);

    let mut out = Vec::new();
    let mut seen = HashSet::new();

    for (kind, shelf) in &shelves {
        let title_low = shelf_header_title(shelf).to_ascii_lowercase();
        let is_release_shelf = title_low.contains("new")
            && (title_low.contains("album")
                || title_low.contains("single")
                || title_low.contains("release"));
        if is_release_shelf || *kind == "gridRenderer" {
            collect_albums_recursive(shelf, "", &mut out, &mut seen, limit);
            if out.len() >= limit {
                return out;
            }
        }
    }

    out
}

pub fn extract_artist_cover(resp: &Value) -> String {
    fn search_cards_and_items(node: &Value) -> Option<String> {
        match node {
            Value::Array(arr) => {
                for elem in arr {
                    if let Some(url) = search_cards_and_items(elem) {
                        return Some(url);
                    }
                }
                None
            }
            Value::Object(map) => {
                if let Some(card) = map.get("musicCardShelfRenderer") {
                    let cover = extract_cover(card, "");
                    if !cover.is_empty() {
                        return Some(cover);
                    }
                }
                if let Some(item) = map.get("musicResponsiveListItemRenderer") {
                    let cover = extract_cover(item, "");
                    if !cover.is_empty() {
                        return Some(cover);
                    }
                }
                for val in map.values() {
                    if matches!(val, Value::Object(_) | Value::Array(_)) {
                        if let Some(url) = search_cards_and_items(val) {
                            return Some(url);
                        }
                    }
                }
                None
            }
            _ => None,
        }
    }

    search_cards_and_items(resp).unwrap_or_default()
}

fn find_album_header(node: &Value) -> Option<&Value> {
    let top_candidates = [
        node.pointer("/header/musicResponsiveHeaderRenderer"),
        node.pointer("/header/musicDetailHeaderRenderer"),
        node.pointer("/header/musicHeaderRenderer"),
        node.pointer("/header/musicVisualHeaderRenderer"),
        node.pointer(
            "/contents/twoColumnBrowseResultsRenderer/tabs/0/tabRenderer/content/sectionListRenderer/contents/0/musicResponsiveHeaderRenderer",
        ),
        node.pointer(
            "/contents/twoColumnBrowseResultsRenderer/tabs/0/tabRenderer/content/sectionListRenderer/contents/0/musicDetailHeaderRenderer",
        ),
    ];
    top_candidates.into_iter().flatten().next()
}

pub fn parse_album_response(resp: &Value) -> (String, Vec<Track>) {
    let header = find_album_header(resp);
    let album_title = header
        .and_then(|h| h.get("title"))
        .map(join_runs)
        .unwrap_or_default();
    let album_cover = header.map(|h| extract_cover(h, "")).unwrap_or_default();
    let album_artist = header
        .and_then(|h| {
            h.get("straplineTextOne")
                .map(join_runs)
                .filter(|s| !s.is_empty())
                .or_else(|| {
                    h.pointer("/subtitle/runs")
                        .and_then(Value::as_array)
                        .map(|runs| {
                            let meta = parse_metadata_segments(&[runs], true);
                            meta.artists.join(", ")
                        })
                        .filter(|s| !s.is_empty())
                })
        })
        .unwrap_or_default();

    let track_root = resp
        .pointer("/contents/twoColumnBrowseResultsRenderer/secondaryContents")
        .or_else(|| resp.pointer("/contents/singleColumnBrowseResultsRenderer"))
        .unwrap_or(resp);

    let mut tracks = Vec::new();
    let mut seen = HashSet::new();
    collect_songs_recursive(track_root, &mut tracks, &mut seen, None, false, 200);

    for track in &mut tracks {
        if track.cover_url.is_empty() {
            if !album_cover.is_empty() {
                track.cover_url = album_cover.clone();
            } else {
                track.cover_url = fallback_cover(&track.video_id);
            }
        }
        if track.album.is_empty() && !album_title.is_empty() {
            track.album = album_title.clone();
        }
        if (track.artist.is_empty() || track.artist == DEFAULT_ARTIST) && !album_artist.is_empty() {
            track.artist = album_artist.clone();
        }
    }

    (album_title, tracks)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_durations_reliably() {
        assert_eq!(parse_duration_sec("3:45"), 225);
        assert_eq!(parse_duration_sec("03:05"), 185);
        assert_eq!(parse_duration_sec("1:02:03"), 3723);
        assert_eq!(parse_duration_sec(" 4:10 "), 250);
        assert_eq!(parse_duration_sec("45"), 0);
        assert_eq!(parse_duration_sec("bad:data"), 0);
        assert_eq!(parse_duration_sec(""), 0);
        assert!(is_duration_text("3:45"));
        assert!(is_duration_text("1:02:03"));
        assert!(!is_duration_text("2024"));
        assert!(!is_duration_text("3:4"));
    }

    #[test]
    fn upscales_google_thumbnails_and_falls_back() {
        let raw = "https://lh3.googleusercontent.com/abc123=w120-h120-l90-rj";
        assert_eq!(
            normalize_cover_url(raw, "vid1"),
            "https://lh3.googleusercontent.com/abc123=w544-h544-l90-rj"
        );
        let ggpht = "https://yt3.ggpht.com/xyz=w60-h60-s-l90-rj";
        assert_eq!(
            normalize_cover_url(ggpht, ""),
            "https://yt3.ggpht.com/xyz=w544-h544-l90-rj"
        );
        assert_eq!(
            normalize_cover_url("", "dQw4w9WgXcQ"),
            "https://i.ytimg.com/vi/dQw4w9WgXcQ/hqdefault.jpg"
        );
        assert_eq!(
            normalize_cover_url("//example.com/art.jpg", ""),
            "https://example.com/art.jpg"
        );
    }

    #[test]
    fn sanitizes_ids_like_backend() {
        assert_eq!(safe_id(""), "track");
        assert_eq!(safe_id("ytm-abc/123:xyz!"), "ytm-abc_123_xyz_");
        let long = "a".repeat(120);
        assert_eq!(safe_id(&long).len(), 80);
        assert_eq!(sanitize_id("MPREb_123/../../etc"), "MPREb_123etc");
    }

    #[test]
    fn extracts_songs_from_responsive_list_item_and_dedupes() {
        let item = json!({
            "musicResponsiveListItemRenderer": {
                "playlistItemData": { "videoId": "vid_001" },
                "thumbnail": {
                    "musicThumbnailRenderer": {
                        "thumbnail": {
                            "thumbnails": [
                                { "url": "https://lh3.googleusercontent.com/img1=w60-h60-l90-rj", "width": 60 },
                                { "url": "https://lh3.googleusercontent.com/img1=w120-h120-l90-rj", "width": 120 }
                            ]
                        }
                    }
                },
                "flexColumns": [
                    {
                        "musicResponsiveListItemFlexColumnRenderer": {
                            "text": { "runs": [{ "text": "Idol" }] }
                        }
                    },
                    {
                        "musicResponsiveListItemFlexColumnRenderer": {
                            "text": {
                                "runs": [
                                    { "text": "Song" },
                                    { "text": " • " },
                                    {
                                        "text": "YOASOBI",
                                        "navigationEndpoint": {
                                            "browseEndpoint": {
                                                "browseEndpointContextSupportedConfigs": {
                                                    "browseEndpointContextMusicConfig": {
                                                        "pageType": "MUSIC_PAGE_TYPE_ARTIST"
                                                    }
                                                }
                                            }
                                        }
                                    },
                                    { "text": " • " },
                                    {
                                        "text": "THE BOOK 3",
                                        "navigationEndpoint": {
                                            "browseEndpoint": {
                                                "browseEndpointContextSupportedConfigs": {
                                                    "browseEndpointContextMusicConfig": {
                                                        "pageType": "MUSIC_PAGE_TYPE_ALBUM"
                                                    }
                                                }
                                            }
                                        }
                                    },
                                    { "text": " • " },
                                    { "text": "3:33" }
                                ]
                            }
                        }
                    }
                ]
            }
        });
        let resp = json!({
            "contents": {
                "musicShelfRenderer": {
                    "contents": [item.clone(), item]
                }
            }
        });

        let tracks = extract_songs(&resp, 10);
        assert_eq!(tracks.len(), 1);
        assert_eq!(tracks[0].id, "ytm-vid_001");
        assert_eq!(tracks[0].source, "ytm");
        assert_eq!(tracks[0].video_id, "vid_001");
        assert_eq!(tracks[0].title, "Idol");
        assert_eq!(tracks[0].artist, "YOASOBI");
        assert_eq!(tracks[0].album, "THE BOOK 3");
        assert_eq!(tracks[0].duration_sec, 213);
        assert_eq!(
            tracks[0].cover_url,
            "https://lh3.googleusercontent.com/img1=w544-h544-l90-rj"
        );
    }

    #[test]
    fn extracts_radio_songs_from_playlist_panel_and_excludes_seed() {
        let resp = json!({
            "contents": {
                "playlistPanelRenderer": {
                    "contents": [
                        {
                            "playlistPanelVideoRenderer": {
                                "videoId": "seed_id",
                                "title": { "runs": [{ "text": "Seed Song" }] },
                                "longBylineText": { "runs": [{ "text": "Artist A" }, { "text": " • " }, { "text": "Album A" }, { "text": " • " }, { "text": "2024" }] },
                                "lengthText": { "runs": [{ "text": "4:02" }] },
                                "thumbnail": { "thumbnails": [] }
                            }
                        },
                        {
                            "playlistPanelVideoRenderer": {
                                "videoId": "next_id",
                                "title": { "runs": [{ "text": "Next Song" }] },
                                "longBylineText": {
                                    "runs": [
                                        {
                                            "text": "Artist B",
                                            "navigationEndpoint": {
                                                "browseEndpoint": {
                                                    "browseEndpointContextSupportedConfigs": {
                                                        "browseEndpointContextMusicConfig": {
                                                            "pageType": "MUSIC_PAGE_TYPE_ARTIST"
                                                        }
                                                    }
                                                }
                                            }
                                        },
                                        { "text": " • " },
                                        { "text": "Album B" },
                                        { "text": " • " },
                                        { "text": "2025" }
                                    ]
                                },
                                "lengthText": { "runs": [{ "text": "2:55" }] },
                                "thumbnail": {
                                    "thumbnails": [
                                        { "url": "https://lh3.googleusercontent.com/next=w120-h120-l90-rj", "width": 120 }
                                    ]
                                }
                            }
                        }
                    ]
                }
            }
        });

        let tracks = extract_radio_songs(&resp, "seed_id", 10);
        assert_eq!(tracks.len(), 1);
        assert_eq!(tracks[0].video_id, "next_id");
        assert_eq!(tracks[0].title, "Next Song");
        assert_eq!(tracks[0].artist, "Artist B");
        assert_eq!(tracks[0].album, "Album B");
        assert_eq!(tracks[0].duration_sec, 175);
    }

    #[test]
    fn extracts_album_from_two_row_item() {
        let resp = json!({
            "contents": {
                "musicCarouselShelfRenderer": {
                    "header": {
                        "musicCarouselShelfBasicHeaderRenderer": {
                            "title": { "runs": [{ "text": "New albums & singles" }] }
                        }
                    },
                    "contents": [
                        {
                            "musicTwoRowItemRenderer": {
                                "title": { "runs": [{ "text": "THE BOOK 3" }] },
                                "subtitle": {
                                    "runs": [
                                        { "text": "EP" },
                                        { "text": " • " },
                                        { "text": "YOASOBI" },
                                        { "text": " • " },
                                        { "text": "2023" }
                                    ]
                                },
                                "navigationEndpoint": {
                                    "browseEndpoint": { "browseId": "MPREb_xyz123" }
                                },
                                "thumbnailRenderer": {
                                    "musicThumbnailRenderer": {
                                        "thumbnail": {
                                            "thumbnails": [
                                                { "url": "https://lh3.googleusercontent.com/alb=w226-h226-l90-rj", "width": 226 }
                                            ]
                                        }
                                    }
                                }
                            }
                        }
                    ]
                }
            }
        });

        let releases = extract_explore_new_releases(&resp, 10);
        assert_eq!(releases.len(), 1);
        assert_eq!(releases[0].id, "ytm-alb-MPREb_xyz123");
        assert_eq!(releases[0].browse_id, "MPREb_xyz123");
        assert_eq!(releases[0].release_type, "EP");
        assert_eq!(releases[0].title, "THE BOOK 3");
        assert_eq!(releases[0].artist, "YOASOBI");
        assert_eq!(releases[0].year, "2023");
        assert_eq!(
            releases[0].cover_url,
            "https://lh3.googleusercontent.com/alb=w544-h544-l90-rj"
        );
    }

    #[test]
    fn parses_album_page_and_backfills_cover_and_artist() {
        let resp = json!({
            "contents": {
                "twoColumnBrowseResultsRenderer": {
                    "tabs": [
                        {
                            "tabRenderer": {
                                "content": {
                                    "sectionListRenderer": {
                                        "contents": [
                                            {
                                                "musicResponsiveHeaderRenderer": {
                                                    "title": { "runs": [{ "text": "Test Album" }] },
                                                    "straplineTextOne": { "runs": [{ "text": "Test Artist" }] },
                                                    "thumbnail": {
                                                        "musicThumbnailRenderer": {
                                                            "thumbnail": {
                                                                "thumbnails": [
                                                                    { "url": "https://lh3.googleusercontent.com/cover=w120-h120-l90-rj", "width": 120 }
                                                                ]
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                        ]
                                    }
                                }
                            }
                        }
                    ],
                    "secondaryContents": {
                        "sectionListRenderer": {
                            "contents": [
                                {
                                    "musicShelfRenderer": {
                                        "contents": [
                                            {
                                                "musicResponsiveListItemRenderer": {
                                                    "playlistItemData": { "videoId": "alb_trk_1" },
                                                    "flexColumns": [
                                                        {
                                                            "musicResponsiveListItemFlexColumnRenderer": {
                                                                "text": { "runs": [{ "text": "Opening" }] }
                                                            }
                                                        }
                                                    ],
                                                    "fixedColumns": [
                                                        {
                                                            "musicResponsiveListItemFixedColumnRenderer": {
                                                                "text": { "runs": [{ "text": "2:30" }] }
                                                            }
                                                        }
                                                    ]
                                                }
                                            }
                                        ]
                                    }
                                }
                            ]
                        }
                    }
                }
            }
        });

        let (title, tracks) = parse_album_response(&resp);
        assert_eq!(title, "Test Album");
        assert_eq!(tracks.len(), 1);
        assert_eq!(tracks[0].album, "Test Album");
        assert_eq!(tracks[0].artist, "Test Artist");
        assert_eq!(tracks[0].duration_sec, 150);
        assert_eq!(
            tracks[0].cover_url,
            "https://lh3.googleusercontent.com/cover=w544-h544-l90-rj"
        );
    }

    #[test]
    fn filters_stats_without_dropping_titles_or_artists() {
        assert!(is_stats_text("12M plays"));
        assert!(is_stats_text("1.4B views"));
        assert!(is_stats_text("500K monthly audience"));
        assert!(is_stats_text("No views"));
        assert!(!is_stats_text("Let's Play"));
        assert!(!is_stats_text("A View to a Kill"));
    }

    #[test]
    fn handles_empty_and_malformed_json_without_panicking() {
        assert!(extract_songs(&json!({}), 10).is_empty());
        assert!(extract_songs(&json!(null), 10).is_empty());
        assert!(extract_radio_songs(&json!({"contents": "oops"}), "x", 5).is_empty());
        assert!(extract_albums(&json!([1, 2, 3]), "", 5).is_empty());
        assert_eq!(extract_artist_cover(&json!({})), "");
        let (title, tracks) = parse_album_response(&json!({}));
        assert_eq!(title, "");
        assert!(tracks.is_empty());
    }
}

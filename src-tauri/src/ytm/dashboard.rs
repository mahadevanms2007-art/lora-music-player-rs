use std::collections::HashSet;

use super::parser::safe_id;
use super::types::{
    DailyMix, DashboardRequest, DashboardResponse, FeaturedRelease, NewRelease, QuickPick, Track,
};
use super::YtmClient;

fn dedupe_strs(values: &[String], limit: usize) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for raw in values {
        let s = raw.trim();
        let low = s.to_ascii_lowercase();
        if !s.is_empty() && seen.insert(low) {
            out.push(s.to_string());
            if out.len() >= limit {
                break;
            }
        }
    }
    out
}

fn dedupe_tracks(tracks: Vec<Track>, exclude: &HashSet<String>, limit: usize) -> Vec<Track> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for track in tracks {
        if track.video_id.is_empty() || exclude.contains(&track.video_id) {
            continue;
        }
        if seen.insert(track.video_id.clone()) {
            out.push(track);
            if out.len() >= limit {
                break;
            }
        }
    }
    out
}

struct MixSpec<'a> {
    mix_num: &'a str,
    title: &'a str,
    subtitle: String,
    badge_color: &'a str,
    candidates: Vec<Track>,
    genre_tag: &'a str,
}

fn build_mix(spec: MixSpec<'_>, fallback: &[Track]) -> DailyMix {
    let empty_excl = HashSet::new();
    let mut clean_tracks = dedupe_tracks(spec.candidates, &empty_excl, 12);
    if clean_tracks.is_empty() {
        clean_tracks = fallback.to_vec();
    }

    let cover_url = clean_tracks
        .first()
        .map(|t| t.cover_url.clone())
        .unwrap_or_default();

    let final_subtitle = if !spec.subtitle.trim().is_empty() {
        spec.subtitle
    } else if !clean_tracks.is_empty() {
        let names: Vec<String> = clean_tracks
            .iter()
            .map(|t| t.artist.split(',').next().unwrap_or("").trim().to_string())
            .collect();
        let deduped = dedupe_strs(&names, 3);
        if deduped.is_empty() {
            "Curated for your taste".to_string()
        } else {
            deduped.join(", ")
        }
    } else {
        "Curated for your taste".to_string()
    };

    DailyMix {
        id: format!("daily-mix-{}", spec.mix_num),
        mix_number: spec.mix_num.to_string(),
        title: spec.title.to_string(),
        subtitle: final_subtitle,
        badge_color: spec.badge_color.to_string(),
        cover_url,
        genre: spec.genre_tag.to_string(),
        tracks: clean_tracks,
    }
}

impl YtmClient {
    pub async fn build_dashboard(&self, req: &DashboardRequest) -> anyhow::Result<DashboardResponse> {
        let mut top_artists = dedupe_strs(&req.top_artists, 4);
        let mut top_genres = dedupe_strs(&req.top_genres, 4);
        let recent_searches = dedupe_strs(&req.recent_searches, 5);

        let all_seeds: Vec<_> = req
            .top_tracks
            .iter()
            .chain(req.recent_tracks.iter())
            .collect();

        if top_artists.is_empty() {
            let inferred: Vec<String> = all_seeds
                .iter()
                .filter_map(|t| t.artist.as_deref())
                .map(|a| a.split(',').next().unwrap_or("").to_string())
                .collect();
            top_artists = dedupe_strs(&inferred, 3);
        }
        if top_genres.is_empty() {
            let inferred: Vec<String> = all_seeds
                .iter()
                .filter_map(|t| t.genre.clone())
                .collect();
            top_genres = dedupe_strs(&inferred, 3);
        }

        let primary_genre = top_genres
            .first()
            .cloned()
            .unwrap_or_else(|| "J-Pop".to_string());

        let seed_ids: HashSet<String> = all_seeds
            .iter()
            .filter_map(|t| t.video_id.as_deref())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned)
            .collect();

        let mut primary_watch_vid = all_seeds
            .iter()
            .filter_map(|t| t.video_id.as_deref())
            .map(str::trim)
            .find(|s| !s.is_empty())
            .unwrap_or("")
            .to_string();

        if primary_watch_vid.is_empty() {
            if let Some(seed) = all_seeds.first() {
                let q = format!(
                    "{} {}",
                    seed.title.as_deref().unwrap_or(""),
                    seed.artist.as_deref().unwrap_or("")
                );
                let q = q.trim();
                if !q.is_empty() {
                    if let Ok(found) = self.search_songs(q, 1).await {
                        if let Some(first) = found.first() {
                            primary_watch_vid = first.video_id.clone();
                        }
                    }
                }
            }
        }

        let secondary_watch_vid = req
            .recent_tracks
            .iter()
            .chain(req.top_tracks.iter())
            .filter_map(|t| t.video_id.as_deref())
            .map(str::trim)
            .find(|s| !s.is_empty() && *s != primary_watch_vid)
            .unwrap_or("")
            .to_string();

        let search_query_main = if let Some(q) = recent_searches.first() {
            q.clone()
        } else if let Some(a) = top_artists.first() {
            format!("{a} songs")
        } else {
            "trending anime jpop".to_string()
        };

        let search_query_alt = if let Some(q) = recent_searches.get(1) {
            q.clone()
        } else if let Some(a) = top_artists.get(1) {
            format!("{a} hits")
        } else {
            format!("{primary_genre} viral hits")
        };

        let genre_query = format!("{primary_genre} hits");
        let artist_focus = top_artists
            .first()
            .or_else(|| recent_searches.first())
            .cloned()
            .unwrap_or_default();

        let (
            raw_watch1,
            raw_watch2,
            raw_search1,
            raw_search2,
            raw_genre,
            explore_releases,
            raw_artist_albums,
            artist_avatar,
        ) = tokio::join!(
            async {
                if primary_watch_vid.is_empty() {
                    Vec::new()
                } else {
                    self.radio(&primary_watch_vid, 18).await.unwrap_or_default()
                }
            },
            async {
                if secondary_watch_vid.is_empty() {
                    Vec::new()
                } else {
                    self.radio(&secondary_watch_vid, 12).await.unwrap_or_default()
                }
            },
            async {
                self.search_songs(&search_query_main, 14)
                    .await
                    .unwrap_or_default()
            },
            async {
                self.search_songs(&search_query_alt, 12)
                    .await
                    .unwrap_or_default()
            },
            async {
                self.search_songs(&genre_query, 14)
                    .await
                    .unwrap_or_default()
            },
            async { self.explore_new_releases(14).await.unwrap_or_default() },
            async {
                if artist_focus.is_empty() {
                    Vec::new()
                } else {
                    self.search_albums(&artist_focus, 4)
                        .await
                        .unwrap_or_default()
                }
            },
            async {
                if artist_focus.is_empty() {
                    String::new()
                } else {
                    self.artist_cover(&artist_focus).await.unwrap_or_default()
                }
            },
        );

        let mut primary_excl = HashSet::new();
        if !primary_watch_vid.is_empty() {
            primary_excl.insert(primary_watch_vid.clone());
        }
        let mut related = dedupe_tracks(raw_watch1, &primary_excl, 14);

        let empty_excl = HashSet::new();
        let search_songs_main = dedupe_tracks(raw_search1, &empty_excl, 14);
        let search_songs_alt = dedupe_tracks(raw_search2, &empty_excl, 12);

        let mut secondary_excl = HashSet::new();
        if !secondary_watch_vid.is_empty() {
            secondary_excl.insert(secondary_watch_vid.clone());
        }
        let watch2_songs = dedupe_tracks(raw_watch2, &secondary_excl, 10);
        let mut genre_songs = dedupe_tracks(raw_genre, &empty_excl, 14);

        let mut recommended = Vec::new();
        let mut seen_rec = HashSet::new();
        for batch in [
            &search_songs_main,
            &watch2_songs,
            &search_songs_alt,
            &related,
        ] {
            for song in batch {
                if !seed_ids.contains(&song.video_id) && seen_rec.insert(song.video_id.clone()) {
                    recommended.push(song.clone());
                }
            }
        }

        if related.is_empty() && !recommended.is_empty() {
            related = recommended.iter().take(14).cloned().collect();
        }
        if genre_songs.is_empty() {
            genre_songs = recommended.iter().take(14).cloned().collect();
        }

        let mut new_releases: Vec<NewRelease> = Vec::new();
        let mut seen_alb = HashSet::new();
        for mut alb in raw_artist_albums.into_iter().chain(explore_releases) {
            if alb.browse_id.is_empty() || !seen_alb.insert(alb.browse_id.clone()) {
                continue;
            }
            if alb.artist.is_empty() {
                alb.artist = if !artist_focus.is_empty() {
                    artist_focus.clone()
                } else {
                    "YouTube Music".to_string()
                };
            }
            new_releases.push(alb);
            if new_releases.len() >= 14 {
                break;
            }
        }

        let featured_release = new_releases
            .first()
            .map(|nr| FeaturedRelease::from_release(nr, artist_avatar));

        let mix1_candidates: Vec<Track> = related
            .iter()
            .chain(watch2_songs.iter())
            .cloned()
            .collect();
        let mix2_candidates: Vec<Track> = search_songs_main
            .iter()
            .chain(search_songs_alt.iter())
            .cloned()
            .collect();
        let mix4_candidates: Vec<Track> = search_songs_alt
            .iter()
            .chain(recommended.iter().skip(4))
            .cloned()
            .collect();

        let mix1_subtitle = if top_artists.is_empty() {
            String::new()
        } else {
            top_artists
                .iter()
                .take(3)
                .cloned()
                .collect::<Vec<_>>()
                .join(", ")
        };
        let mix2_subtitle = recent_searches
            .first()
            .map(|s| format!("From search: {s}"))
            .unwrap_or_default();
        let mix4_genre = top_genres
            .get(1)
            .cloned()
            .unwrap_or_else(|| primary_genre.clone());

        let mix_fallback: Vec<Track> = if !recommended.is_empty() {
            recommended.iter().take(10).cloned().collect()
        } else {
            related.iter().take(10).cloned().collect()
        };

        let daily_mixes = vec![
            build_mix(
                MixSpec {
                    mix_num: "01",
                    title: "Daily Mix 01",
                    subtitle: mix1_subtitle,
                    badge_color: "#4be3b5",
                    candidates: mix1_candidates,
                    genre_tag: &primary_genre,
                },
                &mix_fallback,
            ),
            build_mix(
                MixSpec {
                    mix_num: "02",
                    title: "Daily Mix 02",
                    subtitle: mix2_subtitle,
                    badge_color: "#e6ef55",
                    candidates: mix2_candidates,
                    genre_tag: &primary_genre,
                },
                &mix_fallback,
            ),
            build_mix(
                MixSpec {
                    mix_num: "03",
                    title: "Daily Mix 03",
                    subtitle: format!("{primary_genre} & similar artists"),
                    badge_color: "#f06060",
                    candidates: genre_songs.clone(),
                    genre_tag: &primary_genre,
                },
                &mix_fallback,
            ),
            build_mix(
                MixSpec {
                    mix_num: "04",
                    title: "Daily Mix 04",
                    subtitle: "Fresh picks & discovery".to_string(),
                    badge_color: "#6ea8ff",
                    candidates: mix4_candidates,
                    genre_tag: &mix4_genre,
                },
                &mix_fallback,
            ),
        ];

        let mut quick_picks = Vec::new();
        for mix in daily_mixes.iter().take(3) {
            if !mix.tracks.is_empty() {
                let qp_title = if mix.mix_number == "01" && !top_artists.is_empty() {
                    mix.subtitle
                        .split(',')
                        .next()
                        .unwrap_or(&mix.title)
                        .trim()
                        .to_string()
                } else {
                    mix.title.clone()
                };
                quick_picks.push(QuickPick {
                    id: mix.id.clone(),
                    title: qp_title,
                    cover_url: mix.cover_url.clone(),
                    tracks: mix.tracks.clone(),
                });
            }
        }
        if let Some(q) = recent_searches.first() {
            if !search_songs_main.is_empty() {
                quick_picks.push(QuickPick {
                    id: format!("quick-{}", safe_id(q)),
                    title: q.clone(),
                    cover_url: search_songs_main[0].cover_url.clone(),
                    tracks: search_songs_main.iter().take(12).cloned().collect(),
                });
            }
        }
        let genre_mix_title = format!("{primary_genre} Mix");
        if !genre_songs.is_empty() {
            quick_picks.push(QuickPick {
                id: format!("quick-{}", safe_id(&genre_mix_title)),
                title: genre_mix_title,
                cover_url: genre_songs[0].cover_url.clone(),
                tracks: genre_songs.iter().take(12).cloned().collect(),
            });
        }

        recommended.truncate(16);
        related.truncate(14);
        genre_songs.truncate(14);

        Ok(DashboardResponse {
            ok: true,
            top_genre_name: primary_genre,
            featured_release,
            daily_mixes,
            quick_picks,
            recommended,
            related,
            genre_picks: genre_songs,
            new_releases,
        })
    }
}

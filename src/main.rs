use axum::{
    extract::State,
    http::{header, StatusCode, Uri},
    response::{Html, IntoResponse},
    routing::get,
    Router,
};
use std::sync::{atomic::{AtomicU64, Ordering}, Arc, Mutex};
use std::time::Instant;

#[derive(Clone)]
struct AppState {
    visits: Arc<AtomicU64>,
    started: Instant,
    posts_cache: Arc<Mutex<Option<(Instant, String)>>> ,
    constituency_cache: Arc<Mutex<Option<(Instant, String)>>>,
}

fn content_type(path: &str) -> &'static str {
    if path.ends_with(".html") { "text/html; charset=utf-8" }
    else if path.ends_with(".css") { "text/css" }
    else if path.ends_with(".js") { "text/javascript" }
    else if path.ends_with(".png") { "image/png" }
    else if path.ends_with(".jpg") || path.ends_with(".jpeg") { "image/jpeg" }
    else if path.ends_with(".webp") { "image/webp" }
    else if path.ends_with(".svg") { "image/svg+xml" }
    else if path.ends_with(".ico") { "image/x-icon" }
    else if path.ends_with(".xml") { "application/xml" }
    else if path.ends_with(".txt") { "text/plain" }
    else { "application/octet-stream" }
}

async fn serve(State(state): State<AppState>, uri: Uri) -> impl IntoResponse {
    let raw = uri.path().trim_start_matches('/');
    let rel = if raw.is_empty() { "index.html" } else { raw };
    if rel.contains("..") {
        return (StatusCode::BAD_REQUEST, "nope").into_response();
    }
    let full = format!("public/{rel}");
    match std::fs::read(&full) {
        Ok(bytes) => {
            if rel == "index.html" {
                state.visits.fetch_add(1, Ordering::Relaxed);
            }
            ([(header::CONTENT_TYPE, content_type(rel))], bytes).into_response()
        }
        Err(_) => {
            let body = std::fs::read_to_string("public/404.html")
                .unwrap_or_else(|_| "<h1>404 — page not found</h1>".into());
            (StatusCode::NOT_FOUND, Html(body)).into_response()
        }
    }
}

async fn status(State(state): State<AppState>) -> impl IntoResponse {
    let uptime = state.started.elapsed().as_secs();
    ([(header::CONTENT_TYPE, "application/json")],
     format!("{{\"status\":\"live\",\"engine\":\"Rust (Axum)\",\"visits\":{},\"uptime_seconds\":{}}}",
             state.visits.load(Ordering::Relaxed), uptime))
}


fn xml_unescape(s: &str) -> String {
    s.replace("<![CDATA[", "").replace("]]>", "")
        .replace("&amp;", "&").replace("&lt;", "<").replace("&gt;", ">")
        .replace("&quot;", "\"").replace("&#39;", "'").replace("&apos;", "'")
        .trim().to_string()
}

fn tag(block: &str, name: &str) -> String {
    let open = format!("<{name}>");
    let close = format!("</{name}>");
    match (block.find(&open), block.find(&close)) {
        (Some(a), Some(b)) if b > a => xml_unescape(&block[a + open.len()..b]),
        _ => String::new(),
    }
}

fn json_escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
        .replace('\n', " ").replace('\r', " ").replace('\t', " ")
}

async fn posts(State(state): State<AppState>) -> impl IntoResponse {
    {
        let cache = state.posts_cache.lock().unwrap();
        if let Some((when, json)) = &*cache {
            if when.elapsed().as_secs() < 600 {
                return ([(header::CONTENT_TYPE, "application/json")], json.clone()).into_response();
            }
        }
    }
    let xml = match reqwest::get("https://thomaspm.substack.com/feed").await {
        Ok(resp) => resp.text().await.unwrap_or_default(),
        Err(_) => String::new(),
    };
    let mut items = Vec::new();
    for block in xml.split("<item>").skip(1) {
        let block = block.split("</item>").next().unwrap_or("");
        let title = tag(block, "title");
        if title.is_empty() { continue; }
        let link = tag(block, "link");
        let date = tag(block, "pubDate");
        let desc = tag(block, "description");
        // Cover image: enclosure url, or first img in content
        let mut image = String::new();
        if let Some(pos) = block.find("<enclosure") {
            if let Some(u) = block[pos..].find("url=\"") {
                let rest = &block[pos + u + 5..];
                if let Some(end) = rest.find('"') { image = xml_unescape(&rest[..end]); }
            }
        }
        if image.is_empty() {
            if let Some(pos) = block.find("https://substackcdn.com") {
                let rest = &block[pos..];
                let end = rest.find(|c| c == '"' || c == '<' || c == ' ').unwrap_or(rest.len());
                image = xml_unescape(&rest[..end]);
            }
        }
        items.push(format!(
            "{{\"title\":\"{}\",\"link\":\"{}\",\"date\":\"{}\",\"description\":\"{}\",\"image\":\"{}\"}}",
            json_escape(&title), json_escape(&link), json_escape(&date),
            json_escape(&desc), json_escape(&image)));
        if items.len() >= 12 { break; }
    }
    let json = format!("{{\"posts\":[{}]}}", items.join(","));
    *state.posts_cache.lock().unwrap() = Some((Instant::now(), json.clone()));
    ([(header::CONTENT_TYPE, "application/json")], json).into_response()
}


async fn constituency(State(state): State<AppState>) -> impl IntoResponse {
    {
        let cache = state.constituency_cache.lock().unwrap();
        if let Some((when, json)) = &*cache {
            if when.elapsed().as_secs() < 86400 && json.contains("FeatureCollection") {
                return ([(header::CONTENT_TYPE, "application/json")], json.clone()).into_response();
            }
        }
    }
    // ONS Open Geography: Westminster Parliamentary Constituencies July 2024 (BSC)
    // E14001456 = Runnymede and Weybridge
    let url = "https://services1.arcgis.com/ESMARspQHYMw9BZ9/arcgis/rest/services/Westminster_Parliamentary_Constituencies_July_2024_Boundaries_UK_BSC/FeatureServer/0/query?where=PCON24CD%3D%27E14001456%27&outFields=PCON24CD,PCON24NM&f=geojson";
    let body = match reqwest::get(url).await {
        Ok(resp) => resp.text().await.unwrap_or_default(),
        Err(_) => String::new(),
    };
    if body.contains("FeatureCollection") {
        *state.constituency_cache.lock().unwrap() = Some((Instant::now(), body.clone()));
    }
    ([(header::CONTENT_TYPE, "application/json")], body).into_response()
}


async fn branch() -> impl IntoResponse {
    // ONS ward boundaries: Egham Hythe, Egham Town, Thorpe
    let services = [
        "Wards_May_2024_Boundaries_UK_BSC",
        "Wards_December_2024_Boundaries_UK_BSC",
        "Wards_May_2023_Boundaries_UK_BSC",
        "Wards_December_2023_Boundaries_UK_BSC",
    ];
    for svc in services {
        let url = format!(
            "https://services1.arcgis.com/ESMARspQHYMw9BZ9/arcgis/rest/services/{svc}/FeatureServer/0/query?where=WD24CD%20IN%20(%27E05012891%27,%27E05012892%27,%27E05012898%27)%20OR%20WD23CD%20IN%20(%27E05012891%27,%27E05012892%27,%27E05012898%27)&outFields=*&f=geojson"
        );
        if let Ok(resp) = reqwest::get(&url).await {
            if let Ok(body) = resp.text().await {
                if body.contains("FeatureCollection") && body.contains("Egham") {
                    return ([(header::CONTENT_TYPE, "application/json")], body).into_response();
                }
            }
        }
    }
    ([(header::CONTENT_TYPE, "application/json")], "{\"type\":\"FeatureCollection\",\"features\":[]}".to_string()).into_response()
}

#[tokio::main]
async fn main() {
    let state = AppState { visits: Arc::new(AtomicU64::new(0)), started: Instant::now(), posts_cache: Arc::new(Mutex::new(None)), constituency_cache: Arc::new(Mutex::new(None)) };
    let app = Router::new()
        .route("/api/status", get(status))
        .route("/api/posts", get(posts))
        .route("/api/constituency", get(constituency))
        .route("/api/branch", get(branch))
        .fallback(serve)
        .with_state(state);
    let port: u16 = std::env::var("PORT").ok().and_then(|v| v.parse().ok()).unwrap_or(4000);
    let listener = tokio::net::TcpListener::bind(("0.0.0.0", port)).await.unwrap();
    println!("Thomas's website (Rust edition) live at http://127.0.0.1:4000");
    axum::serve(listener, app).await.unwrap();
}

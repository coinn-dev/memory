//! Bakes in the Google sign-in client from google-client.json in the project folder (committed, so
//! every copy built from the repo can sign in; a desktop-app client ID is public by design, Google
//! treats its "secret" as non-confidential). A private google-oauth.json overrides it. Without it the app still runs and
//! looks for the same file next to Memory.exe or in %APPDATA%\Memory at sign-in time.

fn field(json: &str, key: &str) -> Option<String> {
    let i = json.find(&format!("\"{key}\""))?;
    let rest = &json[i + key.len() + 2..];
    let rest = &rest[rest.find(':')? + 1..];
    let start = rest.find('"')? + 1;
    let end = start + rest[start..].find('"')?;
    Some(rest[start..end].to_string())
}

fn main() {
    // Where updates are published (written by `npm run release`): baked in so copies on other PCs update too.
    println!("cargo:rerun-if-changed=../release.config.json");
    if let Some(repo) = std::fs::read_to_string("../release.config.json").ok().and_then(|t| field(&t, "repo")) {
        println!("cargo:rustc-env=MEMORY_UPDATE_URL=https://github.com/{repo}/releases/latest/download/update.json");
    }
    println!("cargo:rerun-if-changed=../google-oauth.json");
    println!("cargo:rerun-if-changed=../google-client.json");
    let text = std::fs::read_to_string("../google-oauth.json").or_else(|_| std::fs::read_to_string("../google-client.json"));
    if let Ok(text) = text {
        if let (Some(id), Some(secret)) = (field(&text, "client_id"), field(&text, "client_secret")) {
            println!("cargo:rustc-env=MEMORY_GOOGLE_ID={id}");
            println!("cargo:rustc-env=MEMORY_GOOGLE_SECRET={secret}");
        }
    }
}

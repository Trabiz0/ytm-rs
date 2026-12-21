//! The Better Lyrics API's check needs a hidden browser window (`turnstile.rs`), which
//! isn't on iOS yet: lyrics come from the other services.

pub fn obtain(_profile_dir: std::path::PathBuf) -> anyhow::Result<String> {
    anyhow::bail!("lyrics verification isn't available on iOS")
}

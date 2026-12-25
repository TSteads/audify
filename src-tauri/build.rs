fn main() {
    // GitHub Actions sets GITHUB_REPOSITORY ("owner/name"). Builds made there
    // link to, and check for updates in, the repository that produced them.
    println!("cargo:rerun-if-env-changed=GITHUB_REPOSITORY");
    tauri_build::build()
}

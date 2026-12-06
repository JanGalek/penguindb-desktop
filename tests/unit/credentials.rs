use super::*;

#[test]
fn development_credentials_do_not_read_or_replace_the_existing_production_account() {
    let production = token_account("https://penguindb.jangalek.dev");
    let local = token_account("http://127.0.0.1:8080");
    assert_eq!(production, "api-token");
    assert_ne!(local, production);
    assert_ne!(local, token_account("http://127.0.0.1:8081"));
    assert_eq!(local, token_account(" http://127.0.0.1:8080/ "));
}

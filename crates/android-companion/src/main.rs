use gphotos_android_companion::{default_mobile_sync_dir, SyncClient};
use std::path::PathBuf;

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 2 {
        eprintln!("Usage: gphotos-android-companion <pairing-qr-json> [pull|push <date> <file>]");
        std::process::exit(1);
    }

    let client = SyncClient::from_pairing_qr(&args[1]).expect("invalid pairing QR JSON");
    client.health_check().await.expect("desktop health check failed");

    match args.get(2).map(|s| s.as_str()) {
        Some("push") => {
            let date = args.get(3).expect("missing YYYY-MM-DD");
            let file = PathBuf::from(args.get(4).expect("missing file path"));
            client
                .push_file_to_desktop(date, &file)
                .await
                .expect("push failed");
            println!("Pushed {} to desktop folder {}", file.display(), date);
        }
        _ => {
            let dest = default_mobile_sync_dir();
            let (dl, skipped) = client.pull_from_desktop(&dest).await.expect("pull failed");
            println!("Synced to {}: {} downloaded, {} skipped", dest.display(), dl, skipped);
        }
    }
}

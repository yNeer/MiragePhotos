use leptos::prelude::*;
use wasm_bindgen::prelude::*;

#[wasm_bindgen(inline_js = r#"
let activeStream = null;
let scanTimer = null;

export async function start_qr_camera(videoId, onDetected, onError) {
    stop_qr_camera();
    try {
        if (!navigator.mediaDevices || !navigator.mediaDevices.getUserMedia) {
            onError("Camera API is not available on this device/browser.");
            return;
        }
        const stream = await navigator.mediaDevices.getUserMedia({
            video: { facingMode: { ideal: "environment" } },
            audio: false
        });
        activeStream = stream;
        const video = document.getElementById(videoId);
        if (!video) {
            onError("Video element not found.");
            return;
        }
        video.srcObject = stream;
        await video.play();

        if (!("BarcodeDetector" in window)) {
            onError("Camera opened, but BarcodeDetector is unavailable—use mDNS Discover or paste QR JSON below.");
            return;
        }
        const detector = new window.BarcodeDetector({ formats: ["qr_code"] });
        scanTimer = setInterval(async () => {
            try {
                if (!activeStream || video.readyState < 2) return;
                const codes = await detector.detect(video);
                if (codes && codes.length > 0 && codes[0].rawValue) {
                    const val = codes[0].rawValue;
                    stop_qr_camera();
                    onDetected(val);
                }
            } catch (_) {}
        }, 350);
    } catch (err) {
        onError("Camera permission denied or unavailable: " + (err && err.message ? err.message : String(err)));
    }
}

export function stop_qr_camera() {
    if (scanTimer) {
        clearInterval(scanTimer);
        scanTimer = null;
    }
    if (activeStream) {
        activeStream.getTracks().forEach(t => t.stop());
        activeStream = null;
    }
}

export function media_id_at_point(x, y) {
    const el = document.elementFromPoint(x, y);
    if (!el) return null;
    const card = el.closest("[data-media-id]");
    return card ? card.getAttribute("data-media-id") : null;
}
"#)]
extern "C" {
    #[wasm_bindgen]
    fn start_qr_camera(
        video_id: &str,
        on_detected: &Closure<dyn FnMut(String)>,
        on_error: &Closure<dyn FnMut(String)>,
    );
    #[wasm_bindgen]
    pub fn stop_qr_camera();
    #[wasm_bindgen]
    pub fn media_id_at_point(x: f64, y: f64) -> Option<String>;
}

#[component]
pub fn QrScannerModal(
    on_scanned: Callback<String>,
    on_close: Callback<()>,
) -> impl IntoView {
    let (cam_error, set_cam_error) = signal::<Option<String>>(None);

    Effect::new(move |_| {
        let on_ok = Closure::wrap(Box::new(move |val: String| {
            on_scanned.run(val);
        }) as Box<dyn FnMut(String)>);

        let on_err = Closure::wrap(Box::new(move |err: String| {
            set_cam_error.set(Some(err));
        }) as Box<dyn FnMut(String)>);

        start_qr_camera("mirage-qr-video", &on_ok, &on_err);
        on_ok.forget();
        on_err.forget();
    });

    on_cleanup(|| {
        stop_qr_camera();
    });

    view! {
        <div class="disclaimer-overlay" role="dialog" aria-modal="true">
            <div class="disclaimer-modal" style="max-width: 480px;">
                <div class="card-header">
                    <h2 class="card-title">"Scan Desktop Pairing QR"</h2>
                    <button
                        class="m3-btn outlined"
                        on:click=move |_| {
                            stop_qr_camera();
                            on_close.run(());
                        }
                    >
                        "Close"
                    </button>
                </div>

                <div class="qr-camera-frame">
                    <video id="mirage-qr-video" autoplay playsinline muted style="width: 100%; border-radius: 18px; background: #000; max-height: 320px; object-fit: cover;"></video>
                    <div class="qr-reticle"></div>
                </div>

                {move || cam_error.get().map(|e| view! {
                    <div class="error-banner">{e}</div>
                })}

                <p class="page-subtitle" style="text-align: center;">
                    "Point your camera at the QR code shown in Desktop → Mobile Sync."
                </p>
            </div>
        </div>
    }
}

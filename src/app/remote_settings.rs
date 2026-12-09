//! The "Remote control" section of the Settings page (spec §8.1, §8.2).
//!
//! The pairing link carries the secret: it is kept only in memory while
//! remote control is on and shown only here (QR and link behind "Show QR
//! code"), never logged and never saved in `settings.json`.

use super::*;
use crate::remote::crypto::Secret;
use crate::remote::relay::{HttpRelay, RELAY_URL};
use crate::remote::secret_store;

/// The phone page; the key goes into the fragment, which no browser sends.
const PAGE_URL: &str = "https://dennis-guse.de/adbhelper/remote/";
/// Texture pixels per QR module.
const QR_SCALE: usize = 6;
/// White modules around the code, as the QR standard asks for.
const QR_QUIET: usize = 4;
/// Shown size of the QR code.
const QR_SIZE: f32 = 240.0;

/// UI state of the remote settings section.
#[derive(Default)]
pub(super) struct RemoteUi {
    /// The link with the secret, while remote control is on.
    pairing_url: Option<String>,
    /// QR code and link are visible (hidden by default, spec §8.1).
    show_qr: bool,
    qr: Option<egui::TextureHandle>,
    /// "Generate new code" waits for its confirmation.
    confirm_new_code: bool,
    /// Why starting or a new code failed, or why the worker stopped.
    error: Option<String>,
    /// Outcome of the last "Copy link" click.
    copy_result: Option<Result<(), String>>,
}

/// The link a phone opens: the page with the secret in the fragment.
pub(super) fn pairing_url(secret: &Secret) -> String {
    format!("{PAGE_URL}#k={}", secret.to_b64())
}

/// The relay the worker talks to. Debug builds may point it elsewhere with
/// `ADBHELPER_RELAY_URL`; release builds always use [`RELAY_URL`].
fn relay_url() -> String {
    #[cfg(debug_assertions)]
    if let Some(url) = std::env::var("ADBHELPER_RELAY_URL")
        .ok()
        .filter(|url| !url.trim().is_empty())
    {
        return url.trim().to_owned();
    }
    RELAY_URL.to_owned()
}

/// The QR code of `url` (ECC medium, 4-module quiet zone), black on white.
pub(super) fn qr_image(url: &str) -> egui::ColorImage {
    let code = qrcodegen::QrCode::encode_text(url, qrcodegen::QrCodeEcc::Medium)
        .expect("the pairing link fits into a QR code");
    let size = usize::try_from(code.size()).expect("QR size is positive");
    let side = (size + 2 * QR_QUIET) * QR_SCALE;
    let quiet = i32::try_from(QR_QUIET).expect("small constant");
    let mut pixels = vec![egui::Color32::WHITE; side * side];
    for (index, pixel) in pixels.iter_mut().enumerate() {
        let module =
            |pixel: usize| i32::try_from(pixel / QR_SCALE).expect("QR side fits into i32") - quiet;
        // Outside the code `get_module` is false, which gives the quiet zone.
        if code.get_module(module(index % side), module(index / side)) {
            *pixel = egui::Color32::BLACK;
        }
    }
    egui::ColorImage::new([side, side], pixels)
}

/// [`qr_image`] as a texture; sharp edges when scaled.
pub(super) fn qr_texture(context: &egui::Context, url: &str) -> egui::TextureHandle {
    context.load_texture(
        "remote-pairing-qr",
        qr_image(url),
        egui::TextureOptions::NEAREST,
    )
}

/// The status line: off without a worker, else what the worker reported.
fn status_text(running: bool, status: &RemoteStatus, now: Instant) -> String {
    if !running {
        return tr!("remote-status-off").into();
    }
    match status {
        RemoteStatus::Connecting => tr!("remote-status-connecting").into(),
        RemoteStatus::Ok { phone_seen: None } => tr!("remote-status-none").into(),
        RemoteStatus::Ok {
            phone_seen: Some((dev, seen)),
        } => tr!(
            "remote-status-seen",
            dev = dev,
            seconds = now.saturating_duration_since(*seen).as_secs()
        ),
        RemoteStatus::Backoff { reason, .. } => tr!("remote-status-backoff", reason = reason),
    }
}

impl PlayerApp {
    /// Switches remote control on with the saved secret, or a new one when
    /// there is none yet.
    pub(super) fn start_remote(&mut self, context: &egui::Context) {
        match secret_store::load_or_create() {
            Ok((secret, created)) => {
                if created {
                    self.log(tr!("remote-code-created"));
                }
                self.run_remote(secret, context);
            }
            Err(error) => {
                self.stop_remote();
                self.log(tr!("remote-error-start", error = error.clone()));
                self.remote_ui.error = Some(tr!("remote-error-start", error = error));
            }
        }
    }

    /// Switches remote control off; the secret stays, so paired phones work
    /// again when it is switched on.
    pub(super) fn stop_remote(&mut self) {
        self.detach_remote();
        self.remote_enabled = false;
        self.remote_ui = RemoteUi::default();
    }

    /// The worker thread ended on its own (it only does so by a bug): it is
    /// not restarted, the switch goes off and says why.
    pub(super) fn remote_worker_died(&mut self) {
        self.stop_remote();
        self.log(tr!("remote-worker-stopped"));
        self.remote_ui.error = Some(tr!("remote-worker-stopped").into());
    }

    /// Replaces the secret and restarts the worker with it; every paired
    /// phone is locked out. On failure the old code keeps working.
    fn new_remote_code(&mut self, context: &egui::Context) {
        match secret_store::create() {
            Ok(secret) => {
                let show_qr = self.remote_ui.show_qr;
                self.run_remote(secret, context);
                self.remote_ui.show_qr = show_qr;
                self.log(tr!("remote-new-code-done"));
            }
            Err(error) => {
                self.log(tr!("remote-error-new-code", error = error.clone()));
                self.remote_ui.error = Some(tr!("remote-error-new-code", error = error));
            }
        }
    }

    fn run_remote(&mut self, secret: Secret, context: &egui::Context) {
        self.detach_remote();
        self.remote_ui = RemoteUi {
            pairing_url: Some(pairing_url(&secret)),
            ..RemoteUi::default()
        };
        let wake = context.clone();
        let relay = Box::new(HttpRelay::new(&relay_url()));
        let handle = RemoteHandle::start(secret, relay, move || wake.request_repaint());
        self.attach_remote(handle);
        self.remote_enabled = true;
    }

    /// The "Remote control" card of the Settings page.
    pub(super) fn show_remote_settings(&mut self, ui: &mut egui::Ui) {
        let context = ui.ctx().clone();
        card(ui, |ui| {
            ui.strong(tr!("remote-title"));
            let available = cfg!(windows);
            let mut on = self.remote_enabled;
            ui.add_enabled(
                available,
                egui::Checkbox::new(&mut on, tr!("remote-switch")),
            );
            if !available {
                ui.label(tr!("remote-unavailable-platform"));
            }
            if on != self.remote_enabled {
                if on {
                    self.start_remote(&context);
                } else {
                    self.stop_remote();
                }
            }
            if let Some(error) = &self.remote_ui.error {
                ui.add(
                    egui::Label::new(egui::RichText::new(error).color(ColorTokens::DANGER_HOVER))
                        .wrap(),
                );
            }
            ui.label(status_text(
                self.remote.is_some(),
                &self.remote_status,
                Instant::now(),
            ));
            let Some(url) = self.remote_ui.pairing_url.clone() else {
                return;
            };
            if self.remote.is_none() {
                return;
            }
            ui.add_space(SpaceTokens::SM);
            ui.add(egui::Label::new(tr!("remote-how-to")).wrap());
            ui.small(tr!("remote-bookmark-sync-note"));
            ui.add_space(SpaceTokens::SM);
            ui.horizontal(|ui| {
                let toggle = if self.remote_ui.show_qr {
                    tr!("remote-hide-qr")
                } else {
                    tr!("remote-show-qr")
                };
                if ui.button(toggle).clicked() {
                    self.remote_ui.show_qr = !self.remote_ui.show_qr;
                    if !self.remote_ui.show_qr {
                        self.remote_ui.qr = None;
                    }
                }
                if ui.button(tr!("remote-copy-link")).clicked() {
                    self.remote_ui.copy_result = Some(crate::clipboard::copy_text(&url));
                }
                if ui.button(tr!("remote-new-code")).clicked() {
                    self.remote_ui.confirm_new_code = true;
                }
            });
            match &self.remote_ui.copy_result {
                Some(Ok(())) => {
                    ui.small(tr!("remote-link-copied"));
                }
                Some(Err(error)) => {
                    ui.colored_label(
                        ColorTokens::DANGER_HOVER,
                        tr!("remote-link-copy-failed", error = error),
                    );
                }
                None => {}
            }
            if self.remote_ui.show_qr {
                let texture = self
                    .remote_ui
                    .qr
                    .get_or_insert_with(|| qr_texture(&context, &url));
                ui.add_space(SpaceTokens::SM);
                ui.add(egui::Image::new(&*texture).fit_to_exact_size(egui::vec2(QR_SIZE, QR_SIZE)));
                ui.add(egui::Label::new(egui::RichText::new(&url).monospace()).wrap());
            }
        });
        self.confirm_new_remote_code(&context);
    }

    /// Asks before "Generate new code" disconnects every paired phone.
    fn confirm_new_remote_code(&mut self, context: &egui::Context) {
        if !self.remote_ui.confirm_new_code {
            return;
        }
        let (mut yes, mut cancel) = (false, false);
        let response = egui::Modal::new(egui::Id::unique("remote-new-code-confirm"))
            .frame(crate::design_system::panel_frame())
            .show(context, |ui| {
                ui.set_width(420.0);
                ui.add(egui::Label::new(tr!("remote-new-code-confirm")).wrap());
                ui.add_space(SpaceTokens::MD);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    yes = ui.button(tr!("remote-new-code")).clicked();
                    cancel = ui.button(tr!("remote-cancel")).clicked();
                });
            });
        if yes || cancel || response.should_close() {
            self.remote_ui.confirm_new_code = false;
        }
        if yes && self.remote.is_some() {
            self.new_remote_code(context);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::remote::crypto::Keys;
    use crate::remote::secret_store::{self, MemoryStore};

    #[test]
    fn status_line_says_off_without_a_worker() {
        let now = Instant::now();
        assert_eq!(
            status_text(false, &RemoteStatus::Connecting, now),
            tr!("remote-status-off")
        );
        assert_eq!(
            status_text(true, &RemoteStatus::Connecting, now),
            tr!("remote-status-connecting")
        );
        let seen = RemoteStatus::Ok {
            phone_seen: Some(("7F3A".into(), now)),
        };
        let text = status_text(true, &seen, now + Duration::from_secs(12));
        assert!(text.contains("7F3A") && text.contains("12"), "{text}");
    }

    #[test]
    fn pairing_url_round_trips_secret() {
        let secret = Secret::generate();
        let url = pairing_url(&secret);
        let encoded = url
            .strip_prefix("https://dennis-guse.de/adbhelper/remote/#k=")
            .expect("page URL with the key in the fragment");
        let back = Secret::from_b64(encoded).expect("valid key");
        assert_eq!(back.to_b64(), secret.to_b64());
        assert_eq!(
            Keys::derive(&back).box_to_pc,
            Keys::derive(&secret).box_to_pc
        );
    }

    #[test]
    fn new_code_changes_mailbox_ids() {
        let store = MemoryStore::default();
        let (first, _) = secret_store::load_or_create_in(&store).unwrap();
        let (again, _) = secret_store::load_or_create_in(&store).unwrap();
        assert_eq!(
            again.to_b64(),
            first.to_b64(),
            "switching on keeps the code"
        );
        let second = secret_store::create_in(&store).unwrap();
        let (old, new) = (Keys::derive(&first), Keys::derive(&second));
        assert_ne!(old.box_to_pc, new.box_to_pc);
        assert_ne!(old.box_to_phone, new.box_to_phone);
        assert_ne!(pairing_url(&first), pairing_url(&second));
        let stored = secret_store::load_from(&store).unwrap();
        assert_eq!(stored.to_b64(), second.to_b64(), "the new code is kept");
    }

    #[test]
    fn qr_code_has_a_white_quiet_zone() {
        let image = qr_image(&pairing_url(&Secret::generate()));
        let [width, height] = image.size;
        assert_eq!(width, height);
        let modules = width / QR_SCALE;
        assert_eq!(modules * QR_SCALE, width);
        // Version n has 4n + 17 modules, plus 4 quiet modules on each side.
        assert_eq!((modules - 2 * QR_QUIET - 17) % 4, 0);
        let quiet = QR_QUIET * QR_SCALE;
        for y in 0..height {
            for x in 0..width {
                if x < quiet || y < quiet || x >= width - quiet || y >= height - quiet {
                    assert_eq!(image.pixels[y * width + x], egui::Color32::WHITE);
                }
            }
        }
        // The top-left finder pattern starts right inside the quiet zone.
        assert_eq!(image.pixels[quiet * width + quiet], egui::Color32::BLACK);
    }
}

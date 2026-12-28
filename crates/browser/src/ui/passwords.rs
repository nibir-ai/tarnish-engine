use super::*;
use crate::vault::{self, Clip, Login, OpenVault};
use age::secrecy::SecretString;
use std::{
    path::PathBuf,
    sync::mpsc::{self, Receiver},
    time::{Duration, Instant},
};
use zeroize::{Zeroize, Zeroizing};

#[derive(PartialEq)]
enum Mode {
    List,
    Edit(Option<usize>),
    Delete(usize),
    Change,
}
pub(super) struct Passwords {
    unlocked: Option<OpenVault>,
    job: Option<std::thread::JoinHandle<()>>,
    pending: Option<Receiver<Option<OpenVault>>>,
    mode: Mode,
    master: Zeroizing<String>,
    repeat: Zeroizing<String>,
    old: Zeroizing<String>,
    draft: Login,
    search: Zeroizing<String>,
    message: String,
    active: Instant,
    clip: Option<Clip>,
}
fn secret(ui: &mut Ui, value: &mut String, hint: &str) -> bool {
    let mut output = TextEdit::singleline(value)
        .password(true)
        .char_limit(1024)
        .hint_text(hint)
        .margin(Margin::symmetric(9, 8))
        .desired_width(f32::INFINITY)
        .show(ui);
    output.state.clear_undoer();
    output.state.store(ui.ctx(), output.response.id);
    output.response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))
}
impl Default for Passwords {
    fn default() -> Self {
        Self {
            unlocked: None,
            job: None,
            pending: None,
            mode: Mode::List,
            master: Default::default(),
            repeat: Default::default(),
            old: Default::default(),
            draft: Login::default(),
            search: Default::default(),
            message: String::new(),
            active: Instant::now(),
            clip: None,
        }
    }
}
impl Passwords {
    pub(super) fn lock(&mut self) {
        let clip = self.clip.take();
        let job = self.job.take();
        *self = Self {
            clip,
            job,
            ..Self::default()
        };
    }
    pub(super) fn shutdown(&mut self) {
        self.lock();
        self.clip = None;
        if let Some(job) = self.job.take() {
            let _ = job.join();
        }
    }
    fn run(
        &mut self,
        ctx: &Context,
        job: impl FnOnce() -> anyhow::Result<OpenVault> + Send + 'static,
    ) {
        self.lock();
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        let ctx = ctx.clone();
        self.job = Some(std::thread::spawn(move || {
            let _ = tx.send(job().ok());
            ctx.request_repaint();
        }));
    }
    pub(super) fn tick(&mut self, ctx: &Context) {
        if self.job.as_ref().is_some_and(|j| j.is_finished())
            && let Some(job) = self.job.take()
        {
            let _ = job.join();
        }
        if self.job.is_some() {
            ctx.request_repaint_after(Duration::from_millis(50));
        }
        if let Some(clip) = &self.clip {
            let remaining = clip.remaining();
            if remaining.is_zero() {
                self.clip = None;
            } else {
                ctx.request_repaint_after(remaining);
            }
        }
        let idle = Duration::from_secs(180);
        if ctx.input(|i| !i.focused) || self.active.elapsed() >= idle {
            self.lock();
            return;
        }
        if let Some(receiver) = &self.pending {
            match receiver.try_recv() {
                Ok(Some(vault)) => {
                    self.pending = None;
                    self.unlocked = Some(vault);
                    self.active = Instant::now();
                }
                Ok(None) | Err(mpsc::TryRecvError::Disconnected) => {
                    self.lock();
                    self.message =
                        "Vault operation failed. Check your passphrase and the vault file.".into();
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        if self.unlocked.is_some()
            || self.pending.is_some()
            || !self.master.is_empty()
            || !self.repeat.is_empty()
        {
            if ctx.input(|i| {
                i.events.iter().any(|e| {
                    matches!(
                        e,
                        Event::Key { pressed: true, .. }
                            | Event::PointerButton { pressed: true, .. }
                            | Event::Text(_)
                    )
                })
            }) {
                self.active = Instant::now();
            }
            ctx.request_repaint_after(idle.saturating_sub(self.active.elapsed()));
        } else {
            self.active = Instant::now();
        }
    }

    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        path: Option<PathBuf>,
        current: &Url,
        memory: &mut crate::memory::Monitor,
        limit: crate::memory::Limit,
    ) -> Option<Url> {
        let mut permit = || memory.permit(limit, 160 * crate::memory::MIB, "Processing the vault");
        let Some(path) = path else {
            ui.label("The vault is unavailable in private windows. Open Tarnished with your regular profile to use it.");
            return None;
        };
        let ctx = ui.ctx().clone();
        ui.spacing_mut().item_spacing.y = 9.;
        if self.pending.is_some() || self.job.is_some() {
            ui.spinner();
            ui.label("Processing encrypted vault…");
            return None;
        }
        if !self.message.is_empty() {
            ui.colored_label(ACCENT, &self.message);
        }
        if self.unlocked.is_none() {
            let exists = path.exists();
            ui.add_space(12.);
            ui.heading(if exists {
                "Unlock your vault"
            } else {
                "Create a local vault"
            });
            ui.label("Your logins are encrypted on this computer. The vault locks after three idle minutes or when Tarnished loses focus.");
            if !exists {
                ui.colored_label(
                    DANGER,
                    "Use test logins during this preview. Tarnished cannot recover a lost passphrase.",
                );
            }
            let mut submitted = secret(ui, &mut self.master, "Vault passphrase");
            if !exists {
                submitted = secret(ui, &mut self.repeat, "Confirm passphrase");
            }
            if ui
                .add_sized(
                    [ui.available_width(), 36.],
                    Button::new(
                        RichText::new(if exists {
                            "Unlock"
                        } else {
                            "Create encrypted vault"
                        })
                        .color(BASE),
                    )
                    .fill(ACCENT),
                )
                .clicked()
                || submitted
            {
                if !permit() {
                    return None;
                }
                if exists {
                    let pass = SecretString::from(std::mem::take(&mut *self.master));
                    self.run(&ctx, move || OpenVault::unlock(&path, pass));
                } else {
                    match vault::passphrase(&mut self.master, &mut self.repeat) {
                        Ok(pass) => self.run(&ctx, move || OpenVault::create(&path, pass)),
                        Err(e) => self.message = e.to_string(),
                    }
                }
            }
            ui.weak("Use a unique passphrase of 16 or more characters.");
            ui.add_space(10.);
            ui.weak("Only encrypted backups are supported. No cloud sync.");
            return None;
        }
        let mut navigate = None;
        let mut write = false;
        if ui.button("Lock now").clicked() {
            self.lock();
            self.clip = None;
            return None;
        }
        ui.separator();
        let db = self.unlocked.as_mut().unwrap();
        match self.mode {
            Mode::List => {
                ui.horizontal(|ui| {
                    if ui.button("Add login").clicked() {
                        self.draft = Login {
                            origin: if current.scheme() == "https" {
                                current.origin().ascii_serialization()
                            } else {
                                "https://".into()
                            },
                            password: String::new(),
                            username: String::new(),
                        };
                        self.mode = Mode::Edit(None);
                        self.message.clear();
                    }
                    if ui.button("Change passphrase").clicked() && permit() {
                        self.mode = Mode::Change;
                        self.message.clear();
                    }
                });
                ui.add(
                    TextEdit::singleline(&mut *self.search)
                        .hint_text("Find a site or account")
                        .desired_width(f32::INFINITY),
                );
                let search = self.search.to_lowercase();
                let here = current.origin().ascii_serialization();
                let mut rows: Vec<_> = db
                    .entries()
                    .iter()
                    .enumerate()
                    .filter(|(_, entry)| {
                        entry.origin.contains(&search)
                            || entry.username.to_lowercase().contains(&search)
                    })
                    .collect();
                rows.sort_by_key(|(_, entry)| entry.origin != here);
                if rows.is_empty() {
                    ui.weak("No matching logins.");
                }
                for (i, entry) in rows {
                    ui.push_id(i, |ui| {
                        ui.separator();
                        if entry.origin == here {
                            ui.colored_label(ACCENT, "Current site");
                        }
                        if ui.link(&entry.origin).clicked() {
                            navigate = Url::parse(&entry.origin).ok();
                        }
                        ui.label(&entry.username);
                        ui.horizontal_wrapped(|ui| {
                            if ui.small_button("Copy user").clicked() {
                                ctx.copy_text(entry.username.clone());
                            }
                            if ui.small_button("Copy password").clicked() {
                                self.clip = None;
                                match Clip::set(&entry.password) {
                                    Ok(clip) => {
                                        self.clip = Some(clip);
                                        self.message =
                                            "Copied. Tarnished will try to clear it in 20 seconds."
                                                .into();
                                        ctx.request_repaint();
                                    }
                                    Err(_) => {
                                        self.message = "Could not access the clipboard.".into()
                                    }
                                }
                            }
                            if ui.small_button("Edit").clicked() {
                                self.draft = entry.clone();
                                self.mode = Mode::Edit(Some(i));
                                self.message.clear();
                            }
                            if ui.small_button("Delete").clicked() {
                                self.mode = Mode::Delete(i);
                            }
                        });
                    });
                }
                ui.separator();
                ui.weak("Copy only into a verified destination. Other apps and clipboard managers may keep copies. Tarnished never sends a password to a page.");
                if ui.button("Create encrypted backup").clicked() {
                    self.message = match vault::backup(&path) {
                        Ok(p) => format!("Saved {}", p.display()),
                        Err(_) => "Could not create the backup. Check disk access.".into(),
                    };
                }
            }
            Mode::Edit(index) => {
                ui.heading(if index.is_some() {
                    "Edit login"
                } else {
                    "New login"
                });
                ui.label("HTTPS site");
                ui.text_edit_singleline(&mut self.draft.origin);
                ui.label("Username");
                ui.text_edit_singleline(&mut self.draft.username);
                ui.label("Password");
                secret(ui, &mut self.draft.password, "Enter password");
                if ui.button("Generate 24 characters").clicked() {
                    self.draft.password.zeroize();
                    match vault::generate() {
                        Ok(p) => self.draft.password = p,
                        Err(e) => self.message = e.to_string(),
                    }
                }
                ui.horizontal(|ui| {
                    if ui.button("Save login").clicked() && permit() {
                        match db.save_login(self.draft.clone(), index) {
                            Ok(()) => write = true,
                            Err(e) => self.message = e.to_string(),
                        }
                    }
                    if ui.button("Cancel").clicked() {
                        self.draft = Default::default();
                        self.mode = Mode::List;
                        self.message.clear();
                    }
                });
            }
            Mode::Delete(i) => {
                ui.label(format!(
                    "Remove the saved login for {} at {}?",
                    db.entries()[i].username,
                    db.entries()[i].origin
                ));
                if ui.button("Delete login").clicked() && permit() {
                    db.delete(i);
                    write = true;
                }
                if ui.button("Cancel").clicked() {
                    self.mode = Mode::List;
                }
            }
            Mode::Change => {
                ui.heading("Change passphrase");
                secret(ui, &mut self.old, "Current passphrase");
                secret(ui, &mut self.master, "New passphrase");
                secret(ui, &mut self.repeat, "Confirm new passphrase");
                if ui.button("Cancel").clicked() {
                    self.master.zeroize();
                    self.old.zeroize();
                    self.repeat.zeroize();
                    self.mode = Mode::List;
                } else if ui.button("Change passphrase").clicked() && permit() {
                    match vault::passphrase(&mut self.master, &mut self.repeat) {
                        Ok(new) => {
                            let old = SecretString::from(std::mem::take(&mut *self.old));
                            let db = self.unlocked.take().unwrap();
                            self.run(&ctx, move || db.change_master(&path, old, new));
                            return None;
                        }
                        Err(e) => self.message = e.to_string(),
                    }
                }
            }
        }
        if write {
            let db = self.unlocked.take().unwrap();
            self.run(&ctx, move || db.persist(&path));
        }
        navigate
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn focus_and_idle_clear_credentials_and_drafts() {
        for focused in [false, true] {
            let mut p = Passwords::default();
            p.master.push_str("dummy");
            p.draft.password.push_str("dummy");
            if focused {
                p.active = Instant::now() - Duration::from_secs(185);
            }
            let ctx = Context::default();
            let _ = ctx.run(
                RawInput {
                    focused,
                    ..Default::default()
                },
                |ctx| p.tick(ctx),
            );
            assert!(p.master.is_empty() && p.draft.password.is_empty());
        }
    }
}

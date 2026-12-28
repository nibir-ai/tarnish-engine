use super::*;
use crate::extensions::{Extension, MAX_EXTENSIONS};
use std::{path::Path, sync::Arc};

impl Browser {
    pub(super) fn restore_extensions(&mut self) {
        for saved in self.profile.state.extensions.iter().take(MAX_EXTENSIONS) {
            match Extension::load(&saved.path) {
                Ok(mut extension) if extension.installed().digest == saved.digest => {
                    extension.enabled = saved.enabled;
                    Arc::make_mut(&mut self.loader.extensions).push(extension);
                }
                _ => {
                    self.extension_error = format!(
                        "Extension changed or missing. Review the folder again to enable it. {}",
                        saved.path.display()
                    )
                }
            }
        }
    }
    pub(super) fn extension_panel(&mut self, ui: &mut Ui) {
        ui.label("Unpacked Chrome and Edge extensions");
        ui.weak("Manifest V3 content scripts only. CSS runs on matching web pages. JavaScript requires experimental scripts for that HTTPS site. No store, background workers or browser permissions.");
        ui.add_space(6.);
        if ui
            .add(
                TextEdit::singleline(&mut self.extension_path)
                    .hint_text("Folder containing manifest.json")
                    .desired_width(f32::INFINITY),
            )
            .changed()
        {
            self.review = None;
        }
        if ui.button("Review folder").clicked()
            && self.permit(8 * crate::memory::MIB, "Loading an extension")
        {
            self.extension_error.clear();
            self.review = None;
            let path = Path::new(self.extension_path.trim());
            if !path.is_absolute() {
                self.extension_error = "Enter the full folder path.".into();
            } else {
                match Extension::load(path) {
                    Ok(e) => self.review = Some(e),
                    Err(e) => self.extension_error = format!("{e:#}"),
                }
            }
        }
        if !self.extension_error.is_empty() {
            ui.colored_label(DANGER, &self.extension_error);
        }
        let mut changed = false;
        if let Some(review) = &self.review {
            ui.separator();
            ui.strong(format!("{} · {}", review.name, review.version));
            ui.label(review.summary());
            ui.label(
                "This extension can read and change matching pages. Only enable code you trust.",
            );
            if ui.button("Enable extension").clicked() {
                let e = self.review.take().unwrap();
                let list = Arc::make_mut(&mut self.loader.extensions);
                list.retain(|old| old.path != e.path);
                if list.len() >= MAX_EXTENSIONS {
                    self.extension_error = "Remove an extension first. Eight are supported.".into();
                } else {
                    list.push(e);
                    self.extension_path.clear();
                    changed = true;
                }
            }
        }
        ui.separator();
        ui.strong("Installed");
        if self.loader.extensions.is_empty() {
            ui.weak("No extensions enabled yet.");
        }
        let mut edit = None;
        for (i, e) in self.loader.extensions.iter().enumerate() {
            ui.push_id(i, |ui| {
                ui.label(format!("{} · {}", e.name, e.version));
                ui.weak(e.summary());
                ui.horizontal(|ui| {
                    if ui
                        .button(if e.enabled { "Disable" } else { "Enable" })
                        .clicked()
                    {
                        edit = Some((i, false));
                    }
                    if ui.button("Remove").clicked() {
                        edit = Some((i, true));
                    }
                });
            });
        }
        if let Some((i, remove)) = edit {
            let list = Arc::make_mut(&mut self.loader.extensions);
            if remove {
                list.remove(i);
            } else {
                list[i].enabled = !list[i].enabled;
            }
            changed = true;
        }
        if changed {
            self.profile.change().extensions = self
                .loader
                .extensions
                .iter()
                .map(Extension::installed)
                .collect();
            self.notify(ui.ctx(), "Extensions updated. Reload open pages to apply.");
        }
        ui.weak("Changes apply on the next navigation. Reload any open page to apply them there.");
        if ui.button("Reload this tab").clicked() {
            self.reload();
        }
    }
    pub(super) fn open_file(&mut self, path: &Path, ctx: &Context) {
        if let Ok(path) = path.canonicalize() {
            if path.is_dir() {
                self.folder = path;
                self.library_filter.clear();
                self.panel(Some(Panel::Files));
                return;
            }
            if path.is_file()
                && let Ok(url) = Url::from_file_path(path)
            {
                if self.navigate(url) {
                    self.panel(None);
                }
                return;
            }
        }
        self.notify(ctx, "File or directory is unavailable");
    }
    pub(super) fn files(&mut self, ui: &mut Ui) {
        ui.weak("Open a local page or image. You can also drop a file onto the browser.");
        let field = ui.add(
            TextEdit::singleline(&mut self.library_filter)
                .hint_text("File or folder path")
                .desired_width(f32::INFINITY),
        );
        if ui.button("Open").clicked()
            || (field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)))
        {
            let file = self.folder.join(self.library_filter.trim());
            self.open_file(&file, ui.ctx());
            return;
        }
        ui.separator();
        if ui.button("Parent folder").clicked() {
            self.folder.pop();
        }
        ui.weak(self.folder.display().to_string());
        let Ok(entries) = std::fs::read_dir(&self.folder) else {
            ui.label("Folder is unreadable");
            return;
        };
        let mut files = entries
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().to_string_lossy().into_owned();
                if name.starts_with('.') {
                    return None;
                }
                Some((!e.file_type().ok()?.is_dir(), name, e.path()))
            })
            .take(512)
            .collect::<Vec<_>>();
        files.sort();
        for (file, name, path) in files {
            if ui
                .button(if file { name } else { format!("{name}/") })
                .clicked()
            {
                self.open_file(&path, ui.ctx());
                break;
            }
        }
    }
}

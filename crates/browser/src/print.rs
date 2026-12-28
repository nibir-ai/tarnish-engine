//! Print a live renderer into a bounded, image-only A4 PDF. The parent
//! chooses the output file. Neither its path nor the PDF enters the child.
use crate::ipc::{Draw, Session};
use anyhow::{Context, Result, ensure};
use flate2::{Compression, write::ZlibEncoder};
use pdf_writer::{Content, Filter, Finish, Name, Pdf, Rect, Ref};
use std::{io::Write, path::Path, sync::mpsc};
use tarnish_engine::View;

pub const ESTIMATE: u64 = 144 * crate::memory::MIB;
pub type Progress = mpsc::Receiver<Result<usize>>;
const MAX_PAGES: u32 = 50;
const MAX_BYTES: usize = 32 * 1024 * 1024;

pub fn save(session: &mut Session, mut view: View, path: &Path) -> Result<usize> {
    ensure!(!session.loading(), "Wait for the page to finish loading");
    ensure!(!path.exists(), "Choose a new filename");
    let folder = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut file = tempfile::NamedTempFile::new_in(folder)?;
    // Render at twice the CSS resolution, leaving margins for a printer.
    view.width = 720;
    view.height = 1044;
    view.scale = 2.;
    view.scroll = 0;
    let [width, height] = view.pixels().context("Invalid print size")?;
    let mut pdf = Pdf::new();
    let mut ids = Ref::new(1);
    let catalog = ids.bump();
    let tree = ids.bump();
    pdf.catalog(catalog).pages(tree);
    let mut pages = Vec::new();
    let mut total = 0;
    loop {
        let (info, rgba) = session.rasterize(Draw { view, click: None })?;
        ensure!(
            info.content_height <= MAX_PAGES * view.height,
            "PDF exceeds 50 pages"
        );
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
        let mut row = vec![0; width as usize * 3];
        for pixels in rgba.chunks_exact(width as usize * 4) {
            for (dest, src) in row
                .as_chunks_mut::<3>()
                .0
                .iter_mut()
                .zip(pixels.as_chunks::<4>().0)
            {
                dest.copy_from_slice(&src[..3]);
            }
            encoder.write_all(&row)?;
        }
        let compressed = encoder.finish()?;
        total += compressed.len();
        ensure!(total <= MAX_BYTES, "PDF images exceed 32 MiB");
        let image = ids.bump();
        let mut raster = pdf.image_xobject(image, &compressed);
        raster.filter(Filter::FlateDecode);
        raster
            .width(width as i32)
            .height(height as i32)
            .bits_per_component(8);
        raster.color_space().device_rgb();
        raster.finish();
        let name = Name(b"PageImage");
        let content = ids.bump();
        let mut place = Content::new();
        place.transform([540., 0., 0., 783., 27.5, 29.5]);
        place.x_object(name);
        pdf.stream(content, &place.finish());
        let page = ids.bump();
        pages.push(page);
        let mut sheet = pdf.page(page);
        sheet
            .parent(tree)
            .media_box(Rect::new(0., 0., 595., 842.))
            .contents(content);
        sheet.resources().x_objects().pair(name, image);
        view.scroll += view.height;
        if view.scroll >= info.content_height {
            break;
        }
    }
    let count = pages.len();
    pdf.pages(tree).count(count as i32).kids(pages);
    file.write_all(&pdf.finish())?;
    file.persist_noclobber(path).context("Could not save PDF")?;
    Ok(count)
}

//! PDF engine (prototype).
//! * Structure operations (merge, split, rotate) use `lopdf` (pure Rust, MIT).
//! * Rendering pages to images uses PDFium (BSD/Apache) loaded at runtime from a DLL.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use lopdf::{Dictionary, Document, Object, ObjectId};

use crate::error::{Error, Result};
use crate::image_ops::{encode, ImageTarget};
use crate::output::{write_new, OutputName};
use crate::{display_name, Context};

/// Page attributes that may be inherited from parent `Pages` nodes (PDF 32000 §7.7.3.4).
const INHERITABLE: [&[u8]; 4] = [b"MediaBox", b"CropBox", b"Resources", b"Rotate"];

fn load(path: &Path) -> Result<Document> {
    let doc = Document::load(path).map_err(|e| match e {
        lopdf::Error::IO(io) => Error::Read(crate::error::friendly_io(&io)),
        other => Error::Corrupt {
            kind: "PDF",
            detail: other.to_string(),
        },
    })?;
    if doc.is_encrypted() {
        return Err(Error::Unsupported(
            "This PDF is password-protected or encrypted, which isn't supported yet.".into(),
        ));
    }
    if doc.get_pages().is_empty() {
        return Err(Error::Corrupt {
            kind: "PDF",
            detail: "it has no pages".into(),
        });
    }
    Ok(doc)
}

/// Copy inherited attributes onto every page so pages stay correct when moved
/// to a different page tree (merge) or when their parent is discarded (split).
fn materialise_inherited(doc: &mut Document) {
    let pages: Vec<ObjectId> = doc.get_pages().into_values().collect();
    for page_id in pages {
        let mut missing: Vec<(Vec<u8>, Object)> = Vec::new();
        let Ok(page) = doc.get_dictionary(page_id) else {
            continue;
        };
        let mut wanted: Vec<&[u8]> = INHERITABLE
            .iter()
            .copied()
            .filter(|k| !page.has(k))
            .collect();
        let mut parent = page.get(b"Parent").and_then(Object::as_reference).ok();
        let mut guard = 0;
        while let (Some(pid), false) = (parent, wanted.is_empty()) {
            guard += 1;
            if guard > 64 {
                break; // malformed cyclic tree
            }
            let Ok(node) = doc.get_dictionary(pid) else {
                break;
            };
            wanted.retain(|key| match node.get(key) {
                Ok(value) => {
                    missing.push((key.to_vec(), value.clone()));
                    false
                }
                Err(_) => true,
            });
            parent = node.get(b"Parent").and_then(Object::as_reference).ok();
        }
        if let Ok(page) = doc.get_dictionary_mut(page_id) {
            for (key, value) in missing {
                page.set(key, value);
            }
        }
    }
}

fn save_new(doc: &mut Document, name: &OutputName) -> Result<PathBuf> {
    write_new(name, |mut w| {
        doc.save_to(&mut w)
            .map(|_| ())
            .map_err(|e| Error::Write(e.to_string()))
    })
}

/// Merge PDFs in the given order into a new PDF beside the first file.
/// Bookmarks, form fields and document-level attachments are not carried over.
pub fn merge(files: &[PathBuf], ctx: &Context) -> Result<PathBuf> {
    if files.len() < 2 {
        return Err(Error::Unsupported(
            "Merging needs at least two PDFs.".into(),
        ));
    }
    let mut documents = Vec::with_capacity(files.len());
    for (i, file) in files.iter().enumerate() {
        if ctx.is_cancelled() {
            return Err(Error::Cancelled);
        }
        ctx.report(
            i as f32 / files.len() as f32 * 0.8,
            &format!("Reading {}", display_name(file)),
        );
        let mut doc =
            load(file).map_err(|e| Error::Unsupported(format!("{}: {e}", display_name(file))))?;
        materialise_inherited(&mut doc);
        documents.push(doc);
    }

    let mut max_id = 1;
    let mut ordered_pages: Vec<(ObjectId, Object)> = Vec::new();
    let mut all_objects: BTreeMap<ObjectId, Object> = BTreeMap::new();
    for mut doc in documents {
        doc.renumber_objects_with(max_id);
        max_id = doc.max_id + 1;
        for (_, page_id) in doc.get_pages() {
            if let Ok(obj) = doc.get_object(page_id) {
                ordered_pages.push((page_id, obj.clone()));
            }
        }
        all_objects.extend(doc.objects);
    }

    let mut merged = Document::with_version("1.7");
    let page_ids: std::collections::HashSet<ObjectId> =
        ordered_pages.iter().map(|(id, _)| *id).collect();
    for (id, object) in all_objects {
        let type_name = object.type_name().unwrap_or(b"");
        // Drop old catalogs, page-tree nodes and outlines; keep everything pages reference.
        if matches!(type_name, b"Catalog" | b"Pages" | b"Outlines" | b"Outline")
            || page_ids.contains(&id)
        {
            continue;
        }
        merged.objects.insert(id, object);
    }

    let pages_id: ObjectId = (max_id, 0);
    let catalog_id: ObjectId = (max_id + 1, 0);
    let mut kids = Vec::with_capacity(ordered_pages.len());
    for (id, object) in ordered_pages {
        if let Object::Dictionary(mut dict) = object {
            dict.set("Parent", pages_id);
            merged.objects.insert(id, Object::Dictionary(dict));
            kids.push(Object::Reference(id));
        }
    }
    let count = kids.len() as i64;
    let mut pages = Dictionary::new();
    pages.set("Type", "Pages");
    pages.set("Kids", kids);
    pages.set("Count", count);
    merged.objects.insert(pages_id, Object::Dictionary(pages));

    let mut catalog = Dictionary::new();
    catalog.set("Type", "Catalog");
    catalog.set("Pages", pages_id);
    merged
        .objects
        .insert(catalog_id, Object::Dictionary(catalog));
    merged.trailer.set("Root", catalog_id);
    merged.max_id = max_id + 1;
    merged.renumber_objects();
    merged.prune_objects();
    merged.compress();

    ctx.report(0.9, "Saving merged PDF");
    save_new(
        &mut merged,
        &OutputName::beside(&files[0], " (merged)", "pdf"),
    )
}

/// Split a PDF into one file per page: "<name> (page N).pdf".
pub fn split(src: &Path, ctx: &Context) -> Result<Vec<PathBuf>> {
    let mut doc = load(src)?;
    materialise_inherited(&mut doc);
    let page_numbers: Vec<u32> = doc.get_pages().into_keys().collect();
    let total = page_numbers.len();
    let mut outputs = Vec::with_capacity(total);
    for (i, &keep) in page_numbers.iter().enumerate() {
        if ctx.is_cancelled() {
            return Err(Error::Cancelled);
        }
        ctx.report(i as f32 / total as f32, &format!("Page {keep} of {total}"));
        let mut single = doc.clone();
        let remove: Vec<u32> = page_numbers
            .iter()
            .copied()
            .filter(|&n| n != keep)
            .collect();
        single.delete_pages(&remove);
        single.prune_objects();
        single.compress();
        outputs.push(save_new(
            &mut single,
            &OutputName::beside(src, format!(" (page {keep})"), "pdf"),
        )?);
    }
    Ok(outputs)
}

/// Rotate every page by `degrees` (multiple of 90) clockwise.
pub fn rotate(src: &Path, degrees: i64) -> Result<PathBuf> {
    let mut doc = load(src)?;
    materialise_inherited(&mut doc);
    for page_id in doc.get_pages().into_values().collect::<Vec<_>>() {
        if let Ok(page) = doc.get_dictionary_mut(page_id) {
            let current = page.get(b"Rotate").and_then(Object::as_i64).unwrap_or(0);
            page.set("Rotate", (current + degrees).rem_euclid(360));
        }
    }
    doc.compress();
    save_new(&mut doc, &OutputName::beside(src, " (rotated)", "pdf"))
}

/// Render every page to an image using PDFium. 150 DPI, capped at 6000 px per side.
pub fn to_images(
    src: &Path,
    target: ImageTarget,
    pdfium_library: &Path,
    ctx: &Context,
) -> Result<Vec<PathBuf>> {
    use pdfium_render::prelude::*;

    let bindings = Pdfium::bind_to_library(pdfium_library).map_err(|e| {
        Error::Render(format!(
            "could not load PDFium from {}: {e}",
            pdfium_library.display()
        ))
    })?;
    let pdfium = Pdfium::new(bindings);
    let document = pdfium.load_pdf_from_file(src, None).map_err(|e| match e {
        PdfiumError::PdfiumLibraryInternalError(PdfiumInternalError::PasswordError) => {
            Error::Unsupported("This PDF is password-protected, which isn't supported yet.".into())
        }
        other => Error::Corrupt {
            kind: "PDF",
            detail: other.to_string(),
        },
    })?;

    let pages = document.pages();
    let total = pages.len() as usize;
    let config = PdfRenderConfig::new()
        .scale_page_by_factor(150.0 / 72.0)
        .set_maximum_width(6000)
        .set_maximum_height(6000)
        .render_form_data(true);

    let mut outputs = Vec::with_capacity(total);
    for (index, page) in pages.iter().enumerate() {
        if ctx.is_cancelled() {
            return Err(Error::Cancelled);
        }
        ctx.report(
            index as f32 / total.max(1) as f32,
            &format!("Rendering page {} of {total}", index + 1),
        );
        let bitmap = page
            .render_with_config(&config)
            .map_err(|e| Error::Render(e.to_string()))?;
        let image = bitmap.as_image();
        let name = OutputName::beside(src, format!(" (page {})", index + 1), target.extension());
        outputs.push(write_new(&name, |w| encode(&image, target, 90, w))?);
    }
    Ok(outputs)
}

#[cfg(test)]
mod tests {
    use super::*;
    use lopdf::content::{Content, Operation};
    use lopdf::{dictionary, Stream};

    /// Build a small valid PDF whose page size is inherited from the page tree,
    /// with `pages` pages each containing its page number as text.
    pub(crate) fn make_pdf(path: &Path, pages: u32, media_box: [i64; 4]) {
        let mut doc = Document::with_version("1.5");
        let pages_id = doc.new_object_id();
        let font_id = doc.add_object(dictionary! {
            "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica",
        });
        let resources_id =
            doc.add_object(dictionary! { "Font" => dictionary! { "F1" => font_id } });
        let mut kids = vec![];
        for n in 1..=pages {
            let content = Content {
                operations: vec![
                    Operation::new("BT", vec![]),
                    Operation::new("Tf", vec!["F1".into(), 36.into()]),
                    Operation::new("Td", vec![72.into(), 400.into()]),
                    Operation::new("Tj", vec![Object::string_literal(format!("Page {n}"))]),
                    Operation::new("ET", vec![]),
                ],
            };
            let content_id = doc.add_object(Stream::new(dictionary! {}, content.encode().unwrap()));
            let page_id = doc.add_object(dictionary! {
                "Type" => "Page", "Parent" => pages_id, "Contents" => content_id,
            });
            kids.push(page_id.into());
        }
        doc.objects.insert(
            pages_id,
            Object::Dictionary(dictionary! {
                "Type" => "Pages", "Kids" => kids, "Count" => pages as i64,
                "Resources" => resources_id,
                "MediaBox" => media_box.iter().map(|&v| v.into()).collect::<Vec<Object>>(),
            }),
        );
        let catalog_id = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
        doc.trailer.set("Root", catalog_id);
        doc.save(path).unwrap();
    }

    fn media_boxes(path: &Path) -> Vec<Vec<f32>> {
        let doc = Document::load(path).unwrap();
        doc.get_pages()
            .values()
            .map(|&id| {
                let page = doc.get_dictionary(id).unwrap();
                page.get(b"MediaBox")
                    .unwrap()
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|o| o.as_float().unwrap())
                    .collect()
            })
            .collect()
    }

    #[test]
    fn merge_keeps_order_count_and_page_sizes() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("a.pdf");
        let b = dir.path().join("b.pdf");
        make_pdf(&a, 2, [0, 0, 595, 842]); // A4
        make_pdf(&b, 3, [0, 0, 612, 792]); // Letter
        let out = merge(&[a.clone(), b.clone()], &Context::new()).unwrap();
        assert_eq!(out.file_name().unwrap(), "a (merged).pdf");
        let boxes = media_boxes(&out);
        assert_eq!(boxes.len(), 5);
        assert_eq!(boxes[0][2], 595.0);
        assert_eq!(boxes[1][2], 595.0);
        assert_eq!(
            boxes[2][2], 612.0,
            "inherited page size of the 2nd document must survive"
        );
        assert_eq!(boxes[4][2], 612.0);
    }

    #[test]
    fn split_creates_one_file_per_page() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("doc.pdf");
        make_pdf(&src, 3, [0, 0, 595, 842]);
        let outs = split(&src, &Context::new()).unwrap();
        assert_eq!(outs.len(), 3);
        assert_eq!(outs[2].file_name().unwrap(), "doc (page 3).pdf");
        for out in &outs {
            assert_eq!(media_boxes(out).len(), 1);
        }
    }

    #[test]
    fn rotate_adds_to_existing_rotation() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("r.pdf");
        make_pdf(&src, 2, [0, 0, 595, 842]);
        let once = rotate(&src, 90).unwrap();
        let twice = rotate(&once, 270).unwrap();
        for (path, expected) in [(once, 90), (twice, 0)] {
            let doc = Document::load(&path).unwrap();
            for id in doc.get_pages().values() {
                assert_eq!(
                    doc.get_dictionary(*id)
                        .unwrap()
                        .get(b"Rotate")
                        .unwrap()
                        .as_i64()
                        .unwrap(),
                    expected
                );
            }
        }
    }

    #[test]
    fn non_pdf_is_rejected_cleanly() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("fake.pdf");
        std::fs::write(&src, b"%PDF-1.4 garbage").unwrap();
        assert!(rotate(&src, 90).is_err());
        assert_eq!(
            std::fs::read_dir(dir.path()).unwrap().count(),
            1,
            "no output on failure"
        );
    }

    /// Runs only where PDFium is available (CI on Windows sets FILEWHEEL_PDFIUM).
    #[test]
    fn renders_pages_with_pdfium_when_available() {
        let Some(lib) = std::env::var_os("FILEWHEEL_PDFIUM") else {
            eprintln!("FILEWHEEL_PDFIUM not set — skipping PDFium render test");
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("render.pdf");
        make_pdf(&src, 2, [0, 0, 595, 842]);
        let outs = to_images(&src, ImageTarget::Png, Path::new(&lib), &Context::new()).unwrap();
        assert_eq!(outs.len(), 2);
        let img = image::open(&outs[0]).unwrap();
        // 595pt at 150 DPI ≈ 1240 px
        assert!(
            (1230..=1250).contains(&img.width()),
            "width {}",
            img.width()
        );
    }
}

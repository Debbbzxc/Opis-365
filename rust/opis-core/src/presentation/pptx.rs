use std::fs::File;
use std::io::BufReader;
use std::path::Path;

use quick_xml::events::Event;
use quick_xml::Reader;
use zip::ZipArchive;

use crate::detect::is_ole_cfb_file;
use crate::model::{DocBlock, DocumentMetadata, OpisError, PresentationDocument, SlideModel};

use super::common::{
    emu_to_pt_f64, find_descendant, local_name_str, natural_slide_key, parse_xml_tree,
    read_zip_string,
};
use super::pptx_layout::{
    collect_placeholders, load_layout_and_master, parse_clr_map, parse_rels,
    resolve_slide_background, PlaceholderTable,
};
use super::pptx_render::{render_pptx_sp_tree, PptxRenderCtx};
use super::theme::parse_theme;

pub(super) fn parse_pptx(
    path: &str,
    image_cache_dir: &str,
    meta: &mut DocumentMetadata,
) -> Result<PresentationDocument, OpisError> {
    let p = Path::new(path);
    if is_ole_cfb_file(p) {
        meta.is_encrypted = true;
        return Err(OpisError::PasswordRequired);
    }

    let file = File::open(p)?;
    let mut archive = ZipArchive::new(BufReader::new(file)).map_err(|e| OpisError::ParseError {
        detail: format!("Invalid PPTX archive: {e}"),
    })?;

    if let Some(core_xml) = read_zip_string(&mut archive, "docProps/core.xml") {
        if let Some(root) = parse_xml_tree(&core_xml) {
            if let Some(t) = find_descendant(&root, "title")
                .map(|n| n.text.trim().to_string())
                .filter(|s| !s.is_empty())
            {
                meta.title = Some(t);
            }
            if let Some(a) = find_descendant(&root, "creator")
                .map(|n| n.text.trim().to_string())
                .filter(|s| !s.is_empty())
            {
                meta.author = Some(a);
            }
        }
    }

    let theme = read_zip_string(&mut archive, "ppt/theme/theme1.xml")
        .map(|xml| parse_theme(&xml))
        .unwrap_or_default();

    let pres_xml = read_zip_string(&mut archive, "ppt/presentation.xml");
    let pres_rels = read_zip_string(&mut archive, "ppt/_rels/presentation.xml.rels")
        .map(|x| parse_rels(&x, "ppt"))
        .unwrap_or_default();

    let mut slide_w = 720.0_f64;
    let mut slide_h = 540.0_f64;
    let mut slide_names: Vec<String> = Vec::new();

    if let Some(ref pxml) = pres_xml {
        if let Some(proot) = parse_xml_tree(pxml) {
            if let Some(sz) = proot.child("sldSz") {
                if let Some(cx) = sz.attr("cx").and_then(|v| v.parse::<f64>().ok()) {
                    let w = emu_to_pt_f64(cx);
                    if w > 10.0 {
                        slide_w = w;
                    }
                }
                if let Some(cy) = sz.attr("cy").and_then(|v| v.parse::<f64>().ok()) {
                    let h = emu_to_pt_f64(cy);
                    if h > 10.0 {
                        slide_h = h;
                    }
                }
            }
            if let Some(sld_list) = proot.child("sldIdLst") {
                for sld_id in sld_list.children_named("sldId") {
                    if let Some(rel) = sld_id
                        .attrs
                        .iter()
                        .filter(|(k, _)| k == "id")
                        .find_map(|(_, v)| pres_rels.get(v))
                    {
                        slide_names.push(rel.target.clone());
                    }
                }
            }
        }
    }

    if slide_names.is_empty() {
        for i in 0..archive.len() {
            if let Ok(entry) = archive.by_index(i) {
                let name = entry.name();
                if name.starts_with("ppt/slides/slide") && name.ends_with(".xml") {
                    slide_names.push(name.to_string());
                }
            }
        }
        slide_names.sort_by_key(|s| natural_slide_key(s));
    }

    let cache_path = Path::new(image_cache_dir);
    let mut slides: Vec<SlideModel> = Vec::with_capacity(slide_names.len());

    for (idx, slide_path) in slide_names.iter().enumerate() {
        let slide_dir = Path::new(slide_path)
            .parent()
            .and_then(|d| d.to_str())
            .unwrap_or("ppt/slides");
        let file_stem = Path::new(slide_path)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("");
        let rels_path = format!("{slide_dir}/_rels/{file_stem}.rels");

        let slide_rels = read_zip_string(&mut archive, &rels_path)
            .map(|x| parse_rels(&x, slide_dir))
            .unwrap_or_default();

        let layout_path = slide_rels
            .values()
            .find(|r| r.rel_type.ends_with("/slideLayout"))
            .map(|r| r.target.clone());
        let notes_path = slide_rels
            .values()
            .find(|r| r.rel_type.ends_with("/notesSlide"))
            .map(|r| r.target.clone());

        let (layout_root, layout_rels, master_root, master_rels) =
            load_layout_and_master(&mut archive, layout_path.as_deref());

        let color_map = master_root.as_ref().and_then(parse_clr_map);

        let mut placeholders = PlaceholderTable::default();
        if let Some(ref lr) = layout_root {
            collect_placeholders(lr, &theme, color_map.as_ref(), &mut placeholders);
        }
        if let Some(ref mr) = master_root {
            collect_placeholders(mr, &theme, color_map.as_ref(), &mut placeholders);
        }

        let slide_xml = read_zip_string(&mut archive, slide_path).unwrap_or_default();
        let slide_root = parse_xml_tree(&slide_xml);
        let show_master = slide_root
            .as_ref()
            .and_then(|r| r.attr("showMasterSp"))
            .map(|v| v != "0" && v != "false")
            .unwrap_or(true);

        // Background resolution: slide -> layout -> master -> #FFFFFF
        let mut bg_css: Option<String> = None;
        if let Some(csld) = slide_root.as_ref().and_then(|r| r.child("cSld")) {
            bg_css = resolve_slide_background(
                csld,
                &slide_rels,
                &mut archive,
                cache_path,
                &theme,
                color_map.as_ref(),
            );
        }
        if bg_css.is_none() {
            if let Some(csld) = layout_root.as_ref().and_then(|r| r.child("cSld")) {
                bg_css = resolve_slide_background(
                    csld,
                    &layout_rels,
                    &mut archive,
                    cache_path,
                    &theme,
                    color_map.as_ref(),
                );
            }
        }
        if bg_css.is_none() {
            if let Some(csld) = master_root.as_ref().and_then(|r| r.child("cSld")) {
                bg_css = resolve_slide_background(
                    csld,
                    &master_rels,
                    &mut archive,
                    cache_path,
                    &theme,
                    color_map.as_ref(),
                );
            }
        }
        let background_css = bg_css.unwrap_or_else(|| "#FFFFFF".to_string());

        let mut slide_title: Option<String> = None;
        let mut blocks: Vec<DocBlock> = Vec::new();
        let mut html_canvas = String::new();

        // Render non-placeholder background graphics from master & layout
        if show_master {
            if let Some(sp_tree) = master_root
                .as_ref()
                .and_then(|r| r.child("cSld"))
                .and_then(|c| c.child("spTree"))
            {
                let mut ctx = PptxRenderCtx {
                    archive: &mut archive,
                    cache_path,
                    theme: &theme,
                    color_map: color_map.as_ref(),
                    placeholders: &placeholders,
                    slide_w,
                    slide_h,
                    collect_blocks: false,
                    slide_title: &mut slide_title,
                    blocks: &mut blocks,
                };
                render_pptx_sp_tree(sp_tree, &master_rels, &mut ctx, true, None, &mut html_canvas);
            }
            if let Some(sp_tree) = layout_root
                .as_ref()
                .and_then(|r| r.child("cSld"))
                .and_then(|c| c.child("spTree"))
            {
                let mut ctx = PptxRenderCtx {
                    archive: &mut archive,
                    cache_path,
                    theme: &theme,
                    color_map: color_map.as_ref(),
                    placeholders: &placeholders,
                    slide_w,
                    slide_h,
                    collect_blocks: false,
                    slide_title: &mut slide_title,
                    blocks: &mut blocks,
                };
                render_pptx_sp_tree(sp_tree, &layout_rels, &mut ctx, true, None, &mut html_canvas);
            }
        }

        // Render slide elements
        if let Some(sp_tree) = slide_root
            .as_ref()
            .and_then(|r| r.child("cSld"))
            .and_then(|c| c.child("spTree"))
        {
            let mut ctx = PptxRenderCtx {
                archive: &mut archive,
                cache_path,
                theme: &theme,
                color_map: color_map.as_ref(),
                placeholders: &placeholders,
                slide_w,
                slide_h,
                collect_blocks: true,
                slide_title: &mut slide_title,
                blocks: &mut blocks,
            };
            render_pptx_sp_tree(sp_tree, &slide_rels, &mut ctx, false, None, &mut html_canvas);
        }

        let notes = notes_path
            .as_deref()
            .and_then(|np| read_zip_string(&mut archive, np))
            .map(|xml| extract_plain_xml_text(&xml))
            .filter(|s| !s.is_empty());

        slides.push(SlideModel {
            index: idx as u32,
            title: slide_title,
            blocks,
            notes,
            html_canvas,
            background_css,
        });
    }

    meta.page_or_sheet_count = Some(slides.len() as u32);
    Ok(PresentationDocument {
        metadata: meta.clone(),
        slides,
        slide_width_pt: slide_w as f32,
        slide_height_pt: slide_h as f32,
        image_cache_dir: image_cache_dir.to_string(),
    })
}

fn extract_plain_xml_text(xml: &str) -> String {
    let mut r = Reader::from_str(xml);
    let mut out = String::new();
    let mut in_t = false;
    loop {
        match r.read_event() {
            Ok(Event::Start(ref e)) if local_name_str(e.name().as_ref()) == "t" => in_t = true,
            Ok(Event::Text(e)) if in_t => {
                if let Ok(t) = e.unescape() {
                    out.push_str(&t);
                }
            }
            Ok(Event::End(ref e)) => {
                let ln = local_name_str(e.name().as_ref());
                if ln == "t" {
                    in_t = false;
                } else if ln == "p" && !out.is_empty() && !out.ends_with('\n') {
                    out.push('\n');
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    out.trim().to_string()
}

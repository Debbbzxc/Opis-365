use std::collections::HashMap;

use super::docx_styles::{
    DocxBorderSide, DocxBorders, DocxCellMargins, DocxStyles, DocxTableBandStyle, DocxTableLook,
};

#[derive(Clone, Default)]
pub(super) struct TableCellData {
    pub(super) html: String,
    pub(super) colspan: u32,
    pub(super) rowspan: u32,
    pub(super) merged_end_row: usize,
    pub(super) skip: bool,
    pub(super) v_merge_restart: bool,
    pub(super) v_merge_continue: bool,
    pub(super) merged_bottom_override: Option<DocxBorderSide>,
    pub(super) bg_hex: Option<String>,
    pub(super) valign: Option<String>,
    pub(super) width_pt: Option<f32>,
    pub(super) borders: DocxBorders,
    pub(super) margins: DocxCellMargins,
}

impl TableCellData {
    pub(super) fn new() -> Self {
        Self {
            colspan: 1,
            rowspan: 1,
            ..Default::default()
        }
    }
}

#[derive(Clone, Default)]
pub(super) struct TableRowData {
    pub(super) cells: Vec<TableCellData>,
    pub(super) is_header: bool,
    pub(super) height_pt: Option<f32>,
}

pub(super) struct DocxTableState {
    pub(super) rows: Vec<TableRowData>,
    pub(super) cur_row_cells: Vec<TableCellData>,
    pub(super) cur_row_is_header: bool,
    pub(super) cur_row_height_pt: Option<f32>,
    pub(super) grid_cols_pt: Vec<f32>,
    pub(super) style_id: Option<String>,
    pub(super) tbl_borders: DocxBorders,
    pub(super) saw_tbl_borders: bool,
    pub(super) tbl_cell_margins: DocxCellMargins,
    pub(super) tbl_width_css: Option<String>,
    pub(super) tbl_jc: Option<String>,
    pub(super) tbl_look: Option<DocxTableLook>,
    pub(super) in_tbl_pr: bool,
    pub(super) in_tbl_borders: bool,
    pub(super) in_tbl_cell_mar: bool,
    pub(super) in_cell: bool,
    pub(super) in_tc_borders: bool,
    pub(super) in_tc_mar: bool,
    pub(super) cell_buf: String,
    pub(super) cur_cell: TableCellData,
}

impl DocxTableState {
    pub(super) fn new() -> Self {
        Self {
            rows: Vec::new(),
            cur_row_cells: Vec::new(),
            cur_row_is_header: false,
            cur_row_height_pt: None,
            grid_cols_pt: Vec::new(),
            style_id: None,
            tbl_borders: DocxBorders::default(),
            saw_tbl_borders: false,
            tbl_cell_margins: DocxCellMargins::default(),
            tbl_width_css: None,
            tbl_jc: None,
            tbl_look: None,
            in_tbl_pr: false,
            in_tbl_borders: false,
            in_tbl_cell_mar: false,
            in_cell: false,
            in_tc_borders: false,
            in_tc_mar: false,
            cell_buf: String::new(),
            cur_cell: TableCellData::new(),
        }
    }
}

fn resolve_edge_border<'a>(
    cell_edge: Option<&'a DocxBorderSide>,
    table_edge: Option<&'a DocxBorderSide>,
) -> Option<&'a DocxBorderSide> {
    cell_edge.or(table_edge)
}

fn push_border_css(out: &mut String, side_name: &str, edge: Option<&DocxBorderSide>) {
    if let Some(b) = edge {
        if b.none {
            out.push_str(&format!("border-{side_name}:none;"));
        } else if let Some(ref css) = b.css {
            out.push_str(&format!("border-{side_name}:{css};"));
        }
    }
}

pub(super) fn render_table_html(mut tbl: DocxTableState, styles: &DocxStyles) -> String {
    if tbl.rows.is_empty() {
        return String::new();
    }

    let style_props = styles.resolve_table(tbl.style_id.as_deref());
    let look = tbl.tbl_look.unwrap_or(DocxTableLook {
        first_row: style_props.first_row.is_some(),
        last_row: false,
        first_col: false,
        last_col: false,
        no_h_band: style_props.band1_horz.is_none() && style_props.band2_horz.is_none(),
        no_v_band: true,
    });
    let mut effective_borders = style_props.borders;
    effective_borders.merge_from(&tbl.tbl_borders);

    let mut effective_margins = style_props.cell_margins;
    effective_margins.merge_from(&tbl.tbl_cell_margins);

    let effective_width = tbl.tbl_width_css.or(style_props.width_css);
    let effective_jc = tbl.tbl_jc.or(style_props.jc);

    let num_rows = tbl.rows.len();
    let mut num_cols = tbl.grid_cols_pt.len() as u32;
    for row in &tbl.rows {
        let sum: u32 = row.cells.iter().map(|c| c.colspan).sum();
        if sum > num_cols {
            num_cols = sum;
        }
    }

    // Resolve vMerge (restart vs continue) across rows
    let mut active_vmerge: HashMap<u32, (usize, usize)> = HashMap::new();
    for r_idx in 0..num_rows {
        let mut col_cursor = 0u32;
        let cell_count = tbl.rows[r_idx].cells.len();
        for c_idx in 0..cell_count {
            let colspan = tbl.rows[r_idx].cells[c_idx].colspan;
            let is_cont = tbl.rows[r_idx].cells[c_idx].v_merge_continue;
            let is_restart = tbl.rows[r_idx].cells[c_idx].v_merge_restart;
            tbl.rows[r_idx].cells[c_idx].merged_end_row = r_idx;

            if is_cont {
                if let Some(&(owner_r, owner_c)) = active_vmerge.get(&col_cursor) {
                    tbl.rows[owner_r].cells[owner_c].rowspan += 1;
                    tbl.rows[owner_r].cells[owner_c].merged_end_row = r_idx;
                    let cont_bottom = tbl.rows[r_idx].cells[c_idx].borders.bottom.clone();
                    if cont_bottom.is_some() {
                        tbl.rows[owner_r].cells[owner_c].merged_bottom_override = cont_bottom;
                    }
                    tbl.rows[r_idx].cells[c_idx].skip = true;
                }
            } else {
                for k in col_cursor..col_cursor + colspan {
                    active_vmerge.remove(&k);
                }
                if is_restart {
                    active_vmerge.insert(col_cursor, (r_idx, c_idx));
                }
            }
            col_cursor += colspan;
        }
    }

    let has_visible_tbl_border = effective_borders.has_visible_border();
    let any_cell_border = tbl
        .rows
        .iter()
        .flat_map(|r| r.cells.iter())
        .any(|c| c.borders.has_visible_border());

    let mut thead_rows = String::new();
    let mut tbody_rows = String::new();
    let mut header_phase = true;

    for (r_idx, row) in tbl.rows.iter().enumerate() {
        if !row.is_header {
            header_phase = false;
        }
        let in_thead = header_phase && row.is_header;
        let mut row_cells_html = String::new();
        let mut col_cursor = 0u32;

        for cell in &row.cells {
            if !cell.skip {
                let is_last_row = (cell.merged_end_row + 1) >= num_rows;
                let is_last_col = (col_cursor + cell.colspan) >= num_cols;

                // Resolve table style banding (lowest -> highest precedence)
                let mut band_style = DocxTableBandStyle::default();
                let mut apply_band = |b: Option<&DocxTableBandStyle>| {
                    if let Some(bs) = b {
                        if bs.bg_hex.is_some() {
                            band_style.bg_hex = bs.bg_hex.clone();
                        }
                        if bs.text_color_hex.is_some() {
                            band_style.text_color_hex = bs.text_color_hex.clone();
                        }
                        if bs.bold.is_some() {
                            band_style.bold = bs.bold;
                        }
                        band_style.borders.merge_from(&bs.borders);
                    }
                };

                let is_first_row_band = look.first_row && r_idx == 0;
                let is_last_row_band = look.last_row && is_last_row;
                let is_first_col_band = look.first_col && col_cursor == 0;
                let is_last_col_band = look.last_col && is_last_col;

                if !look.no_h_band && !is_first_row_band && !is_last_row_band {
                    let body_r = if look.first_row && style_props.first_row.is_some() {
                        r_idx.saturating_sub(1)
                    } else {
                        r_idx
                    };
                    if body_r % 2 == 0 {
                        apply_band(style_props.band1_horz.as_ref());
                    } else {
                        apply_band(style_props.band2_horz.as_ref());
                    }
                }
                if !look.no_v_band && !is_first_col_band && !is_last_col_band {
                    let body_c = if look.first_col && style_props.first_col.is_some() {
                        col_cursor.saturating_sub(1)
                    } else {
                        col_cursor
                    };
                    if body_c % 2 == 0 {
                        apply_band(style_props.band1_vert.as_ref());
                    } else {
                        apply_band(style_props.band2_vert.as_ref());
                    }
                }
                if is_first_col_band {
                    apply_band(style_props.first_col.as_ref());
                }
                if is_last_col_band {
                    apply_band(style_props.last_col.as_ref());
                }
                if is_last_row_band {
                    apply_band(style_props.last_row.as_ref());
                }
                if is_first_row_band {
                    apply_band(style_props.first_row.as_ref());
                }

                let mut td_style = String::new();
                if let Some(ref bg) = cell.bg_hex.as_ref().or(band_style.bg_hex.as_ref()) {
                    td_style.push_str(&format!("background-color:{bg};"));
                }
                if band_style.bold == Some(true) {
                    td_style.push_str("font-weight:700;");
                }
                if let Some(ref tc) = band_style.text_color_hex {
                    td_style.push_str(&format!("color:{tc};"));
                }
                if let Some(ref va) = cell.valign {
                    let css_va = match va.as_str() {
                        "center" => "middle",
                        "bottom" => "bottom",
                        _ => "top",
                    };
                    td_style.push_str(&format!("vertical-align:{css_va};"));
                }
                if let Some(w) = cell.width_pt {
                    td_style.push_str(&format!("width:{w:.1}pt;"));
                }

                // Borders: per-cell tcBorders override band borders, which override tblBorders
                let top_tbl = if r_idx == 0 {
                    effective_borders.top.as_ref()
                } else {
                    effective_borders.inside_h.as_ref()
                };
                let bot_tbl = if is_last_row {
                    effective_borders.bottom.as_ref()
                } else {
                    effective_borders.inside_h.as_ref()
                };
                let left_tbl = if col_cursor == 0 {
                    effective_borders.left.as_ref()
                } else {
                    effective_borders.inside_v.as_ref()
                };
                let right_tbl = if is_last_col {
                    effective_borders.right.as_ref()
                } else {
                    effective_borders.inside_v.as_ref()
                };

                let cell_bottom = cell
                    .merged_bottom_override
                    .as_ref()
                    .or(cell.borders.bottom.as_ref());
                push_border_css(
                    &mut td_style,
                    "top",
                    resolve_edge_border(
                        cell.borders.top.as_ref().or(band_style.borders.top.as_ref()),
                        top_tbl,
                    ),
                );
                push_border_css(
                    &mut td_style,
                    "bottom",
                    resolve_edge_border(
                        cell_bottom.or(band_style.borders.bottom.as_ref()),
                        bot_tbl,
                    ),
                );
                push_border_css(
                    &mut td_style,
                    "left",
                    resolve_edge_border(
                        cell.borders.left.as_ref().or(band_style.borders.left.as_ref()),
                        left_tbl,
                    ),
                );
                push_border_css(
                    &mut td_style,
                    "right",
                    resolve_edge_border(
                        cell.borders.right.as_ref().or(band_style.borders.right.as_ref()),
                        right_tbl,
                    ),
                );

                // Cell padding from tcMar / tblCellMar
                if let Some(pt) = cell.margins.top.or(effective_margins.top) {
                    td_style.push_str(&format!("padding-top:{pt:.1}pt;"));
                }
                if let Some(pr) = cell.margins.right.or(effective_margins.right) {
                    td_style.push_str(&format!("padding-right:{pr:.1}pt;"));
                }
                if let Some(pb) = cell.margins.bottom.or(effective_margins.bottom) {
                    td_style.push_str(&format!("padding-bottom:{pb:.1}pt;"));
                }
                if let Some(pl) = cell.margins.left.or(effective_margins.left) {
                    td_style.push_str(&format!("padding-left:{pl:.1}pt;"));
                }

                let mut span_attrs = String::new();
                if cell.colspan > 1 {
                    span_attrs.push_str(&format!(" colspan=\"{}\"", cell.colspan));
                }
                if cell.rowspan > 1 {
                    span_attrs.push_str(&format!(" rowspan=\"{}\"", cell.rowspan));
                }

                let tag = if row.is_header { "th" } else { "td" };
                row_cells_html.push_str(&format!(
                    "<{tag}{span_attrs} style=\"{td_style}\">{}</{tag}>",
                    cell.html
                ));
            }
            col_cursor += cell.colspan;
        }

        if row_cells_html.is_empty() {
            continue;
        }

        let tr_style = row
            .height_pt
            .map(|h| format!(" style=\"height:{h:.1}pt;\""))
            .unwrap_or_default();
        let tr_html = format!("<tr{tr_style}>{row_cells_html}</tr>");
        if in_thead {
            thead_rows.push_str(&tr_html);
        } else {
            tbody_rows.push_str(&tr_html);
        }
    }

    if thead_rows.is_empty() && tbody_rows.is_empty() {
        return String::new();
    }

    let mut colgroup_html = String::new();
    let total_grid_w: f32 = tbl.grid_cols_pt.iter().sum();
    let has_colgroup = !tbl.grid_cols_pt.is_empty() && total_grid_w > 0.0;
    if has_colgroup {
        colgroup_html.push_str("<colgroup>");
        for cw in &tbl.grid_cols_pt {
            let pct = (cw / total_grid_w) * 100.0;
            colgroup_html.push_str(&format!("<col style=\"width:{pct:.2}%;\"/>"));
        }
        colgroup_html.push_str("</colgroup>");
    }

    let mut class_attr = String::from("doc-table");
    if tbl.saw_tbl_borders && !has_visible_tbl_border && !any_cell_border {
        class_attr.push_str(" borderless");
    }
    if has_colgroup {
        class_attr.push_str(" fixed-cols");
    }

    let mut tbl_style = String::from("border-collapse:collapse;");
    if let Some(ref w) = effective_width {
        tbl_style.push_str(&format!("width:{w};"));
    }
    match effective_jc.as_deref() {
        Some("center") => tbl_style.push_str("margin-left:auto;margin-right:auto;"),
        Some("right") | Some("end") => tbl_style.push_str("margin-left:auto;margin-right:0;"),
        _ => {}
    }

    let mut inner_sections = String::new();
    if !thead_rows.is_empty() {
        inner_sections.push_str(&format!("<thead>{thead_rows}</thead>"));
    }
    if !tbody_rows.is_empty() {
        inner_sections.push_str(&format!("<tbody>{tbody_rows}</tbody>"));
    }

    format!(
        "<table class=\"{class_attr}\" style=\"{tbl_style}\">{colgroup_html}{inner_sections}</table>"
    )
}

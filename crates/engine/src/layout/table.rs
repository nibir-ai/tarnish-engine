//! Share one set of column tracks across a table. Validate the placement
//! before changing any nodes so unusual structures retain the row fallback.
use super::Builder;
use crate::css::TablePart;
use taffy::prelude::*;

const MAX_COLUMNS: usize = 64;
const MAX_ROWS: usize = 512;

struct Placement {
    node: NodeId,
    row: usize,
    rows: usize,
    column: usize,
    // Rows, captions and groups span every column.
    cols: Option<usize>,
}

impl Placement {
    fn band(node: NodeId, row: usize, rows: usize) -> Self {
        Self {
            node,
            row,
            rows,
            column: 0,
            cols: None,
        }
    }
}

impl Builder<'_> {
    pub(super) fn layout_table(&mut self, style: &mut Style, children: &mut Vec<NodeId>) {
        let mut plan = Vec::new();
        let mut row = 0;
        let mut columns = 0;
        let mut widths = [Dimension::AUTO; MAX_COLUMNS];
        for &group in children.iter() {
            let Some(data) = self.boxes.get(&group) else {
                return;
            };
            let rows = match data.style.table {
                TablePart::Caption => {
                    plan.push(Placement::band(group, row, 1));
                    row += 1;
                    continue;
                }
                TablePart::Group if !data.style.positioned => {
                    let rows = self.tree.children(group).unwrap();
                    if !rows.is_empty() {
                        plan.push(Placement::band(group, row, rows.len()));
                    }
                    rows
                }
                TablePart::Row => vec![group],
                _ => return,
            };
            let end = row + rows.len();
            if end > MAX_ROWS {
                return;
            }
            // Row spans stop at the end of the row group, including rowspan=0.
            let mut occupied_until = [0; MAX_COLUMNS];
            for tr in rows {
                let Some(data) = self.boxes.get(&tr) else {
                    return;
                };
                if data.style.table != TablePart::Row || data.style.positioned {
                    return;
                }
                plan.push(Placement::band(tr, row, 1));
                let mut column = 0;
                for node in self.tree.children(tr).unwrap() {
                    let Some(data) = self.boxes.get(&node) else {
                        return;
                    };
                    let TablePart::Cell { cols, rows } = data.style.table else {
                        return;
                    };
                    if cols > MAX_COLUMNS || plan.len() >= 4096 {
                        return;
                    }
                    while column + cols <= MAX_COLUMNS
                        && occupied_until[column..column + cols]
                            .iter()
                            .any(|&until| until > row)
                    {
                        column += 1;
                    }
                    if column + cols > MAX_COLUMNS {
                        return;
                    }
                    let rows = if rows == 0 {
                        end - row
                    } else {
                        rows.min(end - row)
                    };
                    occupied_until[column..column + cols].fill(row + rows);
                    if cols == 1 && widths[column].is_auto() {
                        widths[column] = data.style.layout.size.width;
                    }
                    plan.push(Placement {
                        node,
                        row,
                        rows,
                        column,
                        cols: Some(cols),
                    });
                    column += cols;
                    columns = columns.max(column);
                }
                row += 1;
            }
        }
        // A single row already has a wrapping, responsive flex layout.
        if !(2..=MAX_ROWS).contains(&row) || columns == 0 {
            return;
        }
        style.display = Display::Grid;
        style.grid_template_columns = widths[..columns]
            .iter()
            .enumerate()
            .map(|(column, w)| {
                if w.is_auto() && column + 1 < columns && widths[columns - 1].is_auto() {
                    // Extra space belongs to the trailing content column.
                    // Avoid stretching narrow row labels and icon columns.
                    minmax(auto(), max_content())
                } else if w.is_auto() {
                    auto()
                } else if w.into_raw().uses_percentage() {
                    percent(w.value().max(0.))
                } else {
                    length(w.value().max(0.))
                }
            })
            .collect();
        children.clear();
        // Retain the row and group boxes behind their cells to preserve
        // backgrounds, ids and hit targets without separate sizing contexts.
        for item in plan {
            let id = item.node;
            let mut s = self.tree.style(id).unwrap().clone();
            if item.cols.is_none() && self.boxes[&id].style.table != TablePart::Caption {
                self.tree.set_children(id, &[]).unwrap();
            }
            s.size.width = auto();
            s.grid_row = Line {
                start: line(item.row as i16 + 1),
                end: span(item.rows as u16),
            };
            s.grid_column = Line {
                start: line(item.column as i16 + 1),
                end: span(item.cols.unwrap_or(columns) as u16),
            };
            self.tree.set_style(id, s).unwrap();
            children.push(id);
        }
    }
}

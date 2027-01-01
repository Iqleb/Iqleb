use super::*;

pub(super) fn table_styles(tree: &Node) -> Result<BTreeMap<String, Node>, SafetyError> {
    tree.all("tblStyle")
        .take(MAX_TABLE_STYLES)
        .filter_map(|style| Some((style.attr("styleId")?.to_owned(), style)))
        .map(|(id, style)| {
            let size = style.size();
            if size > MAX_TABLE_STYLE_NODES {
                return Err(SafetyError::limit(
                    "pptx-model",
                    "elements in a table style",
                    size,
                    MAX_TABLE_STYLE_NODES,
                ));
            }
            Ok((id, style.clone()))
        })
        .collect()
}

#[derive(Clone, Copy)]
pub(super) struct Look {
    first_row: bool,
    last_row: bool,
    first_column: bool,
    last_column: bool,
    banded_rows: bool,
    banded_columns: bool,
}

impl Look {
    fn of(properties: Option<&Node>) -> Self {
        let flag = |name: &str| properties.and_then(|node| node.flag(name)).unwrap_or(false);
        Self {
            first_row: flag("firstRow"),
            last_row: flag("lastRow"),
            first_column: flag("firstCol"),
            last_column: flag("lastCol"),
            banded_rows: flag("bandRow"),
            banded_columns: flag("bandCol"),
        }
    }

    pub(super) fn parts(
        &self,
        row: usize,
        rows: usize,
        column: usize,
        columns: usize,
    ) -> Vec<&'static str> {
        let mut parts = vec!["wholeTbl"];
        if self.banded_rows {
            let band = row.saturating_sub(usize::from(self.first_row));
            if !(self.first_row && row == 0) {
                parts.push(if band % 2 == 0 { "band1H" } else { "band2H" });
            }
        }
        if self.banded_columns {
            let band = column.saturating_sub(usize::from(self.first_column));
            if !(self.first_column && column == 0) {
                parts.push(if band % 2 == 0 { "band1V" } else { "band2V" });
            }
        }
        if self.last_column && column + 1 == columns {
            parts.push("lastCol");
        }
        if self.first_column && column == 0 {
            parts.push("firstCol");
        }
        if self.last_row && row + 1 == rows {
            parts.push("lastRow");
        }
        if self.first_row && row == 0 {
            parts.push("firstRow");
        }
        parts
    }
}

impl ShapeReader<'_> {
    pub(super) fn table(
        &mut self,
        table: &Node,
    ) -> Result<(SimpleTable, TableDetail), SafetyError> {
        let scope = self.scope;
        let style_id = table
            .child("tblPr")
            .and_then(|properties| properties.child("tableStyleId"))
            .map(|id| id.text.trim());
        let style = Style::of(scope, style_id);
        let look = Look::of(table.child("tblPr"));
        let source_rows: Vec<&Node> = table.all("tr").collect();
        let widths = || source_rows.iter().map(|row| row.all("tc").count());
        let columns = widths().max().unwrap_or(0);
        let row_count = source_rows.len();
        self.package
            .budget
            .fill_table(row_count, columns, widths().sum())?;
        let mut rows = Vec::new();
        let mut cell_fills = Vec::new();
        let mut cell_gradients = Vec::new();
        let mut edges = Vec::new();
        let mut spans: Vec<CellSpan> = Vec::new();
        for (row, source) in source_rows.iter().enumerate() {
            let cells: Vec<&Node> = source.all("tc").collect();
            let mut table_cells = Vec::new();
            let mut fills = Vec::new();
            let mut gradients = Vec::new();
            let mut row_edges = Vec::new();
            for column in 0..columns {
                self.control.checkpoint()?;
                if let Some(cell) = cells.get(column) {
                    let span = CellSpan {
                        row,
                        column,
                        rows: span_of(cell, "rowSpan", row_count - row),
                        columns: span_of(cell, "gridSpan", columns - column),
                    };
                    if span.rows * span.columns > 1
                        && spans.len() < MAX_TABLE_SPANS
                        && spans.iter().all(|other| !span.overlaps(other))
                    {
                        spans.push(span);
                    }
                }
                let properties = cells.get(column).and_then(|cell| cell.child("tcPr"));
                let resolved = style.as_ref().map_or_else(Resolved::default, |style| {
                    style.resolve(&scope.colors, &look, (row, column), (row_count, columns))
                });
                let levels = vec![
                    LevelProps {
                        run: resolved.run.clone(),
                        ..LevelProps::default()
                    };
                    LEVELS
                ];
                let chain = [scope.other_styles(), &levels];
                table_cells.push(match cells.get(column) {
                    Some(cell) => TableCell {
                        paragraphs: cell
                            .child("txBody")
                            .map(|body| self.text_body(body, &chain, BodyProps::default()))
                            .transpose()?
                            .map(|body| {
                                body.paragraphs
                                    .into_iter()
                                    .map(|paragraph| paragraph.paragraph)
                                    .collect()
                            })
                            .unwrap_or_default(),
                    },
                    None => TableCell::default(),
                });
                let explicit = properties.and_then(|properties| scope.colors.fill(properties));
                fills.push(match &explicit {
                    Some(ShapeFill::Solid(color)) => Some(*color),
                    Some(_) => None,
                    None => resolved.fill,
                });
                let covered = cells.get(column).is_some_and(|cell| {
                    ["hMerge", "vMerge"]
                        .into_iter()
                        .any(|name| cell.flag(name) == Some(true))
                });
                if !covered
                    && matches!(
                        explicit,
                        Some(
                            ShapeFill::Hatch(_) | ShapeFill::Bitmap(_) | ShapeFill::Unsupported(_)
                        )
                    )
                {
                    self.note(
                        "table cell fill",
                        "a table cell holds a plain colour or a gradient only, so the cell has no fill",
                    );
                }
                gradients.push(match explicit {
                    Some(ShapeFill::Gradient(gradient)) => Some(gradient),
                    _ => None,
                });
                let mut cell_edges = resolved.edges;
                for (slot, name) in cell_edges.iter_mut().zip(["lnT", "lnR", "lnB", "lnL"]) {
                    let own = properties
                        .and_then(|properties| properties.child(name))
                        .map_or(Edge::Unset, |line| Edge::of_line(&scope.colors, line));
                    if own != Edge::Unset {
                        *slot = own;
                    }
                }
                row_edges.push(cell_edges);
            }
            rows.push(TableRow { cells: table_cells });
            cell_fills.push(fills);
            cell_gradients.push(gradients);
            edges.push(row_edges);
        }
        let extent =
            |value: Option<i64>| value.map_or(0, |value| value.clamp(0, MAX_TABLE_EXTENT_EMU));
        let grid: Vec<i64> = table
            .child("tblGrid")
            .into_iter()
            .flat_map(|grid| grid.all("gridCol"))
            .map(|column| extent(column.int("w")))
            .collect();
        let detail = TableDetail {
            column_widths_emu: if grid.len() == columns {
                grid
            } else {
                rows.first()
                    .map_or_else(Vec::new, |row| row.cells.iter().map(|_| 0).collect())
            },
            row_heights_emu: source_rows.iter().map(|row| extent(row.int("h"))).collect(),
            cell_fills,
            cell_gradients,
            cell_borders: cell_borders(edges, columns),
            spans,
        };
        Ok((
            SimpleTable {
                rows,
                ..SimpleTable::default()
            },
            detail,
        ))
    }
}

fn span_of(cell: &Node, name: &str, available: usize) -> usize {
    cell.int(name)
        .map_or(1, |value| usize::try_from(value).unwrap_or(1).max(1))
        .min(available)
}

fn cell_borders(mut edges: Vec<Vec<[Edge; 4]>>, columns: usize) -> Vec<Vec<CellBorders>> {
    if edges
        .iter()
        .flatten()
        .flatten()
        .all(|edge| *edge == Edge::Unset)
    {
        return Vec::new();
    }
    for row in 0..edges.len() {
        for column in 0..columns {
            if let Some(below) = edges.get(row + 1).map(|below| below[column][0]) {
                let joined = edges[row][column][2].shared(below);
                edges[row][column][2] = joined;
                edges[row + 1][column][0] = joined;
            }
            if column + 1 < columns {
                let joined = edges[row][column][1].shared(edges[row][column + 1][3]);
                edges[row][column][1] = joined;
                edges[row][column + 1][3] = joined;
            }
        }
    }
    edges
        .into_iter()
        .map(|row| {
            row.into_iter()
                .map(|[top, right, bottom, left]| CellBorders {
                    top: top.stroke(),
                    right: right.stroke(),
                    bottom: bottom.stroke(),
                    left: left.stroke(),
                })
                .collect()
        })
        .collect()
}

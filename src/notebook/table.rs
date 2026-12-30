use super::{Output, multiline};
use scraper::{Html, Selector};
use serde_json::Value;
use std::{borrow::Cow, cmp::Ordering};

const RESOURCE: &str = "application/vnd.dataresource+json";

/// A resource already has random access. Only HTML needs a separate grid.
pub struct TablePreview(PreviewSource);

enum PreviewSource {
    Resource(Output),
    Html(HtmlTable),
}

struct HtmlTable {
    table: Table,
    named_index: bool,
}

impl TablePreview {
    pub fn original_shape(&self) -> Option<(usize, usize)> {
        match &self.0 {
            PreviewSource::Html(t) => t.table.original_shape,
            PreviewSource::Resource(_) => None,
        }
    }

    pub fn has_named_index(&self) -> bool {
        matches!(&self.0, PreviewSource::Html(t) if t.named_index)
    }

    pub fn dimensions(&self) -> (usize, usize) {
        match &self.0 {
            PreviewSource::Html(t) => (t.table.rows.len(), t.table.columns.len()),
            PreviewSource::Resource(output) => {
                let resource = &output.0["data"][RESOURCE];
                (
                    resource["data"].as_array().unwrap().len(),
                    resource["schema"]["fields"].as_array().unwrap().len(),
                )
            }
        }
    }

    pub fn heading(&self, column: usize) -> &str {
        match &self.0 {
            PreviewSource::Html(t) => &t.table.columns[column],
            PreviewSource::Resource(output) => output.0["data"][RESOURCE]["schema"]["fields"]
                [column]["name"]
                .as_str()
                .unwrap(),
        }
    }

    pub fn value(&self, row: usize, column: usize) -> Cow<'_, str> {
        match &self.0 {
            PreviewSource::Html(t) => Cow::Borrowed(&t.table.rows[row][column]),
            PreviewSource::Resource(output) => resource_value(
                &output.0["data"][RESOURCE]["data"][row],
                self.heading(column),
            ),
        }
    }
}

fn resource_value<'a>(record: &'a Value, column: &str) -> Cow<'a, str> {
    match record.get(column) {
        Some(Value::String(s)) => Cow::Borrowed(s),
        Some(v) => Cow::Owned(v.to_string()),
        None => Cow::Borrowed(""),
    }
}

pub struct Table {
    /// DataFrame dimensions reported by pandas for a truncated representation.
    /// Unlike the displayed grid, these exclude the index column.
    pub original_shape: Option<(usize, usize)>,
    pub columns: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

impl Output {
    pub fn has_table(&self) -> bool {
        self.table_display().is_some()
    }

    /// A cheap scheduling hint. Inspect actual HTML only on a worker.
    pub fn needs_table_check(&self) -> bool {
        let data = &self.0["data"];
        data[RESOURCE]["data"].is_array() || !data["text/html"].is_null()
    }

    pub fn table(&self) -> Option<Table> {
        let data = &self.0["data"];
        Table::resource(&data[RESOURCE]).or_else(|| {
            HtmlTable::parse(&multiline(&data["text/html"])?).map(|parsed| parsed.table)
        })
    }

    pub fn table_preview(&self) -> Option<TablePreview> {
        match self.table_display()? {
            TableDisplay::Inline(preview) => Some(preview),
            TableDisplay::Viewer => None,
        }
    }

    pub(super) fn table_display(&self) -> Option<TableDisplay> {
        let data = &self.0["data"];
        let resource = &data[RESOURCE];
        if resource["data"]
            .as_array()
            .is_some_and(|rows| rows.iter().all(Value::is_object))
            && resource["schema"]["fields"]
                .as_array()
                .is_some_and(|fields| {
                    !fields.is_empty() && fields.iter().all(|field| field["name"].is_string())
                })
        {
            return Some(TableDisplay::Inline(TablePreview(PreviewSource::Resource(
                self.clone(),
            ))));
        }
        // A full DOM for a large result is built only at the user's request.
        const LIMIT: usize = 1024 * 1024;
        let html = &data["text/html"];
        let mut markup = String::new();
        let parts = html
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_else(|| std::slice::from_ref(html));
        for part in parts {
            let text = part.as_str()?;
            if text.len() > LIMIT - markup.len() {
                const PREFIX: usize = 64 * 1024;
                markup.truncate(markup.floor_char_boundary(PREFIX.min(markup.len())));
                let remaining = (PREFIX - markup.len()).min(text.len());
                markup.push_str(&text[..text.floor_char_boundary(remaining)]);
                if !markup.contains("dataframe") {
                    return None;
                }
                let fragment = Html::parse_fragment(&markup);
                return fragment
                    .select(&Selector::parse("table.dataframe").unwrap())
                    .next()
                    .map(|_| TableDisplay::Viewer);
            }
            markup.push_str(text);
        }
        if !markup.contains("dataframe") {
            return None;
        }
        let parsed = HtmlTable::parse(&markup)?;
        Some(TableDisplay::Inline(TablePreview(PreviewSource::Html(
            parsed,
        ))))
    }
}

pub(super) enum TableDisplay {
    Inline(TablePreview),
    Viewer,
}

impl Table {
    fn resource(value: &Value) -> Option<Self> {
        let columns = value["schema"]["fields"]
            .as_array()?
            .iter()
            .map(|field| field["name"].as_str().map(str::to_owned))
            .collect::<Option<Vec<_>>>()?;
        if columns.is_empty() {
            return None;
        }
        let rows = value["data"]
            .as_array()?
            .iter()
            .map(|record| {
                record.as_object()?;
                Some(
                    columns
                        .iter()
                        .map(|column| resource_value(record, column).into_owned())
                        .collect(),
                )
            })
            .collect::<Option<_>>()?;
        Some(Self {
            columns,
            rows,
            original_shape: None,
        })
    }
}

fn pandas_shape(label: &str) -> Option<(usize, usize)> {
    let (rows, columns) = label.trim().split_once(" rows × ")?;
    Some((
        rows.parse().ok()?,
        columns.strip_suffix(" columns")?.parse().ok()?,
    ))
}

fn single_label_gap(before: &str, after: &str) -> bool {
    match (before.parse::<i64>(), after.parse::<i64>()) {
        (Ok(a), Ok(b)) => a.checked_add(2) == Some(b),
        _ => false,
    }
}

impl HtmlTable {
    fn parse(markup: &str) -> Option<Self> {
        let doc = Html::parse_fragment(markup);
        let select = |s: &str| Selector::parse(s).unwrap();
        let table = doc.select(&select("table.dataframe")).next()?;
        if table.select(&select("[colspan], [rowspan]")).any(|cell| {
            ["colspan", "rowspan"]
                .into_iter()
                .any(|key| cell.attr(key).is_some_and(|n| n != "1"))
        }) {
            return None;
        }
        let cells = |row: scraper::ElementRef<'_>| {
            row.child_elements()
                .filter(|c| matches!(c.value().name(), "th" | "td"))
                .map(|c| c.text().collect::<String>().trim().to_owned())
                .collect::<Vec<_>>()
        };
        let header = select("thead > tr");
        let mut headers = table.select(&header);
        let mut columns = cells(headers.next()?);
        let index_row = headers.next();
        if let Some(row) = index_row {
            // pandas gives a named row index its own header line. Only the
            // first cell supplies a label, under the blank top-left corner.
            let labels = cells(row);
            if headers.next().is_some()
                || columns.len() < 2
                || !columns[0].is_empty()
                || labels.len() != columns.len()
                || labels[0].is_empty()
                || labels[1..].iter().any(|s| !s.is_empty())
                || row.child_elements().any(|c| c.value().name() != "th")
            {
                return None;
            }
            columns[0].clone_from(&labels[0]);
        } else if columns.first()?.is_empty() {
            columns[0] = "Index".into();
        }
        let mut rows = table
            .select(&select("tbody > tr"))
            .map(|row| {
                if index_row.is_some() {
                    let mut elements = row.child_elements();
                    if elements.next()?.value().name() != "th"
                        || elements.any(|c| c.value().name() != "td")
                    {
                        return None;
                    }
                }
                let values = cells(row);
                (values.len() == columns.len()).then_some(values)
            })
            .collect::<Option<Vec<_>>>()?;
        // A literal "..." can be real data. Require the adjacent pandas
        // dimensions and a complete marker across the row or column.
        let shape = table
            .next_siblings()
            .find_map(scraper::ElementRef::wrap)
            .filter(|p| p.value().name() == "p")
            .and_then(|p| pandas_shape(&p.text().collect::<String>()));
        let mut original_shape = None;
        if let Some((height, width)) = shape {
            let index = usize::from(table.select(&select("tbody > tr > th")).next().is_some());
            // A single omitted item is replaced one-for-one. For equal
            // dimensions, require pandas notebook markup or a gap in the labels.
            let notebook_repr = table
                .prev_siblings()
                .find_map(scraper::ElementRef::wrap)
                .is_some_and(|element| {
                    element.value().name() == "style" && element.attr("scoped").is_some()
                });
            let omitted = |total: usize, shown: usize, gap: bool| {
                total > shown || (total == shown && shown % 2 == 1 && (notebook_repr || gap))
            };
            let middle = rows.len() / 2;
            if rows.len() >= 3
                && rows[middle].iter().all(|value| value == "...")
                && omitted(
                    height,
                    rows.len(),
                    index == 1 && single_label_gap(&rows[middle - 1][0], &rows[middle + 1][0]),
                )
            {
                rows.remove(middle);
            }
            let data_columns = columns.len().saturating_sub(index);
            let middle = index + data_columns / 2;
            if data_columns >= 3
                && columns[middle] == "..."
                && rows.iter().all(|r| r[middle] == "...")
                && omitted(
                    width,
                    data_columns,
                    single_label_gap(&columns[middle - 1], &columns[middle + 1]),
                )
            {
                columns.remove(middle);
                for row in &mut rows {
                    row.remove(middle);
                }
            }
            if height > rows.len() || width > columns.len().saturating_sub(index) {
                original_shape = shape;
            }
        }
        Some(Self {
            table: Table {
                columns,
                rows,
                original_shape,
            },
            named_index: index_row.is_some(),
        })
    }
}

// Distinct integer IDs can round to the same float. Break ties by magnitude
// without imposing an integer width limit. Use the rounded value for decimal
// and exponent notation so mixed columns still have a consistent ordering.
fn numeric_order(a: &str, b: &str, x: f64, y: f64) -> Ordering {
    fn magnitude(text: &str, value: f64) -> Cow<'_, str> {
        let digits = text.strip_prefix(['+', '-']).unwrap_or(text);
        if digits.bytes().all(|b| b.is_ascii_digit()) {
            Cow::Borrowed(digits.trim_start_matches('0'))
        } else {
            Cow::Owned(format!("{:.0}", value.abs()))
        }
    }
    x.total_cmp(&y).then_with(|| {
        if a == b || x.abs() < (1_u64 << 53) as f64 || x.is_nan() {
            return Ordering::Equal;
        }
        let left = magnitude(a, x);
        let right = magnitude(b, y);
        let order = left.len().cmp(&right.len()).then_with(|| left.cmp(&right));
        if x.is_sign_negative() {
            order.reverse()
        } else {
            order
        }
    })
}

impl Table {
    pub fn indices(&self, query: &str, sort: Option<(usize, bool)>) -> Vec<usize> {
        let query = query.to_lowercase();
        let mut indices: Vec<_> = (0..self.rows.len())
            .filter(|&i| {
                query.is_empty()
                    || self.rows[i]
                        .iter()
                        .any(|cell| cell.to_lowercase().contains(&query))
            })
            .collect();
        if let Some((column, descending)) = sort
            && column < self.columns.len()
        {
            indices.sort_by(|&i, &j| {
                let a = &self.rows[i][column];
                let b = &self.rows[j][column];
                let order = match (a.parse::<f64>(), b.parse::<f64>()) {
                    (Ok(x), Ok(y)) => numeric_order(a, b, x, y),
                    (Ok(_), Err(_)) => Ordering::Less,
                    (Err(_), Ok(_)) => Ordering::Greater,
                    _ => a.cmp(b),
                };
                if descending { order.reverse() } else { order }
            });
        }
        indices
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn sorts_large_signed_and_unsigned_ids_in_both_directions() {
        let table = Table {
            original_shape: None,
            columns: vec!["id".into()],
            rows: [
                "9007199254740993",
                "9007199254740992",
                "-9007199254740992",
                "-9007199254740993",
                "18446744073709551615",
                "18446744073709551614",
                "1.5",
                "missing",
            ]
            .into_iter()
            .map(|s| vec![s.to_owned()])
            .collect(),
        };
        assert_eq!(
            table.indices("", Some((0, false))),
            [3, 2, 6, 1, 0, 5, 4, 7]
        );
        assert_eq!(table.indices("", Some((0, true))), [7, 4, 5, 0, 1, 6, 2, 3]);
    }

    #[test]
    fn extracts_text_and_sorts_without_changing_the_notebook() {
        let markup = r#"<table class="dataframe"><thead><tr><th></th><th>Name</th></tr></thead>
        <tbody><tr><th>10</th><td>A &amp; B</td></tr><tr><th>2</th><td>C</td></tr></tbody></table>"#;
        let output = Output::new(json!({"data":{"text/html":[markup]}}));
        assert!(output.has_table());
        let preview = output.table_preview().unwrap();
        assert_eq!(preview.dimensions(), (2, 2));
        assert_eq!(preview.heading(0), "Index");
        assert_eq!(preview.value(0, 1), "A & B");
        assert_eq!(preview.value(1, 0), "2");
        let t = output.table().unwrap();
        assert_eq!(t.columns, ["Index", "Name"]);
        assert_eq!(t.indices("a & b", None), [0]);
        assert_eq!(t.indices("", Some((0, false))), [1, 0]);
        assert_eq!(output.0["data"]["text/html"][0], markup);
    }

    #[test]
    fn named_index_is_a_heading_and_not_a_data_row() {
        let markup = r#"<table class="dataframe"><thead>
            <tr><th></th><th>Name</th><th>Count</th></tr>
            <tr><th>Group &amp; ID</th><th></th><th></th></tr></thead>
            <tbody><tr><th>G1</th><td>Mercury</td><td>2</td></tr></tbody></table>"#;
        let output = Output::new(json!({"data":{"text/html":markup}}));
        let preview = output.table_preview().unwrap();
        assert!(preview.has_named_index());
        assert_eq!(preview.dimensions(), (1, 3));
        assert_eq!(preview.heading(0), "Group & ID");
        assert_eq!(preview.value(0, 1), "Mercury");
        let table = output.table().unwrap();
        assert_eq!(table.columns, ["Group & ID", "Name", "Count"]);
        assert_eq!(table.rows, [["G1", "Mercury", "2"]]);

        for ambiguous in [
            markup.replace("<th>Count</th>", "<th>Count</th><th></th>"),
            markup.replace("<th></th></tr>", "<th>Other</th></tr>"),
            markup.replace("<th>G1</th>", "<td>G1</td>"),
            markup.replace("</thead>", "<tr><th></th><th></th><th></th></tr></thead>"),
        ] {
            let output = Output::new(json!({"data":{"text/html":ambiguous}}));
            assert!(output.table_preview().is_none());
            assert!(output.table().is_none());
        }
    }

    #[test]
    fn pandas_omissions_are_not_sortable_rows_or_columns() {
        let grid = r#"<table class="dataframe"><thead><tr><th></th><th>A</th><th>...</th><th>Z</th></tr></thead>
        <tbody><tr><th>0</th><td>...</td><td>...</td><td>2</td></tr>
        <tr><th>...</th><td>...</td><td>...</td><td>...</td></tr>
        <tr><th>999</th><td>X</td><td>...</td><td>1</td></tr></tbody></table>"#;
        let html = format!("{grid}\n<p>1000 rows × 26 columns</p>");
        let output = Output::new(json!({"data":{"text/html":html}}));
        let preview = output.table_preview().unwrap();
        assert_eq!(preview.dimensions(), (2, 3));
        assert_eq!(preview.original_shape(), Some((1000, 26)));
        let table = output.table().unwrap();
        assert_eq!(table.original_shape, preview.original_shape());
        assert_eq!(table.columns, ["Index", "A", "Z"]);
        assert_eq!(table.indices("", Some((2, false))), [1, 0]);
        assert_eq!(table.indices("...", None), [0]);
        assert_eq!(output.0["data"]["text/html"], html);
        for footer in ["", "<p>3 rows × 3 columns</p>"] {
            let full = HtmlTable::parse(&format!("{grid}{footer}")).unwrap().table;
            assert_eq!(full.original_shape, None);
            assert_eq!(full.rows.len(), 3);
            assert_eq!(full.columns.len(), 4);
        }
    }

    #[test]
    fn single_pandas_omissions_do_not_count_as_data() {
        let markup = r#"<div><style scoped></style><table class="dataframe">
            <thead><tr><th></th><th>A</th><th>B</th><th>...</th><th>D</th><th>E</th></tr></thead>
            <tbody><tr><th>0</th><td>...</td><td>b</td><td>...</td><td>d</td><td>e</td></tr>
            <tr><th>1</th><td>a</td><td>b</td><td>...</td><td>d</td><td>e</td></tr>
            <tr><th>...</th><td>...</td><td>...</td><td>...</td><td>...</td><td>...</td></tr>
            <tr><th>3</th><td>a</td><td>b</td><td>...</td><td>d</td><td>e</td></tr>
            <tr><th>4</th><td>a</td><td>b</td><td>...</td><td>d</td><td>e</td></tr>
            </tbody></table><p>5 rows × 5 columns</p></div>"#;
        let output = Output::new(json!({"data":{"text/html":markup}}));
        let preview = output.table_preview().unwrap();
        assert_eq!(preview.dimensions(), (4, 5));
        assert_eq!(preview.original_shape(), Some((5, 5)));
        let table = output.table().unwrap();
        assert_eq!(table.columns, ["Index", "A", "B", "D", "E"]);
        assert_eq!(table.indices("...", None), [0]);
        assert_eq!(table.rows[2][0], "3");
        assert_eq!(output.0["data"]["text/html"], markup);

        // Without notebook styling the index gap still identifies the
        // missing row, while the ambiguous text column stays intact.
        let plain = markup.replace("<style scoped></style>", "");
        let table = HtmlTable::parse(&plain).unwrap().table;
        assert_eq!(table.rows.len(), 4);
        assert_eq!(table.columns.len(), 6);
        let numbered = plain
            .replace("<th>B</th>", "<th>1</th>")
            .replace("<th>D</th>", "<th>3</th>");
        let table = HtmlTable::parse(&numbered).unwrap().table;
        assert_eq!(table.columns.len(), 5);
    }

    #[test]
    fn skips_large_or_ambiguous_inline_html() {
        let markup = r#"<table class="dataframe"><thead><tr><th>A</th></tr></thead>
        <tbody><tr><td>42</td></tr></tbody></table>"#;
        let large = Output::new(json!({"data":{"text/html":[markup, " ".repeat(1024 * 1024)]}}));
        assert!(large.table_preview().is_none());
        assert!(matches!(
            large.presentation(),
            super::super::Presentation::TableViewer(_)
        ));
        let split = Output::new(
            json!({"data":{"text/html":markup.split_inclusive("data").collect::<Vec<_>>()}}),
        );
        assert!(split.has_table());
        let prose = Output::new(
            json!({"data":{"text/html":["<p>dataframe</p>", " ".repeat(1024 * 1024)]}}),
        );
        assert!(!prose.has_table());
        let merged = markup.replace("<th>", r#"<th colspan="2">"#);
        let ambiguous = Output::new(json!({"data":{"text/html":merged}}));
        assert!(!ambiguous.has_table());
    }

    #[test]
    fn follows_schema_instead_of_record_order() {
        let output = Output::new(
            json!({"data":{RESOURCE:{"schema":{"fields":[{"name":"a"},{"name":"b"}]},
            "data":[{"b":false,"a":"x"},{"a":null}]}}}),
        );
        let t = output.table().unwrap();
        let preview = output.table_preview().unwrap();
        for (r, row) in t.rows.iter().enumerate() {
            for (c, value) in row.iter().enumerate() {
                assert_eq!(preview.value(r, c), value.as_str());
            }
        }
        assert_eq!(t.rows[0], ["x", "false"]);
        assert_eq!(t.rows[1], ["null", ""]);
    }
}

use super::*;
use std::time::Instant;

const BAD_LIMIT: &str = "limit: int = 'bad'";

fn sales_analysis(size: u64) -> Document {
    let mut doc = Document::blank();
    doc.cells = (1..=size)
        .map(|id| {
            let source = match id {
                1 => "import pandas as pd\nimport numpy as np\nimport matplotlib.pyplot as plt".into(),
                2 => concat!(
                    "rng = np.random.default_rng(42)\n",
                    "orders: pd.DataFrame = pd.DataFrame({",
                    "'day': pd.date_range('2024-01-01', periods=10000, freq='h'), ",
                    "'sku': rng.integers(1000, size=10000), 'qty': rng.integers(1, 10, size=10000)})"
                ).into(),
                3 => BAD_LIMIT.into(),
                4 => concat!(
                    "prices = pd.DataFrame({'sku': np.arange(1000), 'price': rng.uniform(1, 100, 1000)})\n",
                    "sales = orders.merge(prices, on='sku', validate='many_to_one')\n",
                    "sales['amount'] = sales['qty'] * sales['price']"
                ).into(),
                5 => "sales.groupby('sku')['amount'].sum().nlargest(10).plot.bar()\nplt.show()".into(),
                _ => {
                    let sku = (id - 6) / 5;
                    match (id - 6) % 5 {
                        0 => return Cell::new(CellId(id), format!("## Product {sku}"), Kind::Markdown),
                        1 => format!("product_{sku} = sales.loc[sales['sku'] == {sku}]"),
                        2 => format!(
                            "daily_{sku} = product_{sku}.groupby(pd.Grouper(key='day', freq='D'))['amount'].sum()"
                        ),
                        3 => format!("trend_{sku} = daily_{sku}.rolling(7, min_periods=1).mean()"),
                        _ => format!("trend_{sku}.describe(percentiles=[0.5, 0.95])"),
                    }
                }
            };
            Cell::new(CellId(id), source, Kind::Code)
        })
        .collect();
    doc
}

#[test]
#[ignore = "requires MARIUS_TEST_PYTHON with pandas, NumPy and Matplotlib"]
fn pandas_analysis_timings() {
    let timeout = Duration::from_secs(30);
    for size in [100, 1000, 5000] {
        let complete = |app: &mut Headless, prefix: &str, label: &str, phase: &str| {
            app.press_key("mod+a").unwrap();
            let start = Instant::now();
            app.type_text("id:editor", prefix).unwrap();
            let item = format!("text:{label}");
            app.wait_for_within(&item, timeout).unwrap();
            eprintln!("{size} {prefix} {phase} {:?}", start.elapsed());
            assert!(!app.shows("ty + Ruff ⚠"));
            start
        };
        let (mut app, _tmp) = prepare_python_notebook(sales_analysis(size));
        let open = Instant::now();
        app.press_key("mod+o").unwrap();
        app.wait_for_within("id:issues-3", timeout).unwrap();
        eprintln!("{size} cells open {:?}", open.elapsed());
        assert!(app.shows("Python · .venv"));
        assert!(app.shows("ty + Ruff"));
        assert!(!app.shows("ty + Ruff ⚠"));
        app.press("id:source-3").unwrap();
        app.wait_for("id:editor").unwrap();
        // Alternate a real type error and its fix to observe each new report.
        for valid in [true, false, true] {
            app.press_key("mod+a").unwrap();
            let edit = Instant::now();
            let source = if valid { "limit: int = 10" } else { BAD_LIMIT };
            app.type_text("id:editor", source).unwrap();
            if valid {
                app.wait_for_gone("id:issues-3", timeout).unwrap();
            } else {
                app.wait_for_within("id:issues-3", timeout).unwrap();
            }
            eprintln!("{size} recheck {valid} {:?}", edit.elapsed());
            assert!(!app.shows("ty + Ruff ⚠"));
        }
        for (prefix, label) in [
            ("orders.grou", "groupby"),
            ("pd.DataFr", "DataFrame"),
            ("np.percen", "percentile"),
        ] {
            complete(&mut app, prefix, label, "after-edits");
            app.press_key("escape").unwrap();
            app.wait_for_gone(&format!("text:{label}"), timeout)
                .unwrap();
        }
        complete(&mut app, "orders.grou", "groupby", "repeat");

        // Backspacing over a filtered prefix must make other members available.
        for _ in 0..4 {
            app.press_key("backspace").unwrap();
        }
        app.type_text("id:editor", "merg").unwrap();
        app.wait_for_within("text:merge", timeout).unwrap();
        app.press_key("tab").unwrap();
        app.press_key("escape").unwrap();
        app.wait_for("text:orders.merge").unwrap();
        drop(app);

        // Measure the same request immediately after opening a fresh notebook,
        // without prior edits or other completion requests.
        let (mut app, _tmp) = prepare_python_notebook(sales_analysis(size));
        app.press_key("mod+o").unwrap();
        app.wait_for_within("id:issues-3", timeout).unwrap();
        app.press("id:source-3").unwrap();
        app.wait_for("id:editor").unwrap();
        let start = complete(&mut app, "pd.DataFr", "DataFrame", "immediate");
        // A verified early item should be replaced by the full response.
        app.wait_for_gone("text:Used above", timeout).unwrap();
        app.wait_for_within("text:DataFrame", timeout).unwrap();
        eprintln!("{size} pd.DataFr full {:?}", start.elapsed());
        app.press_key("tab").unwrap();
        app.press_key("escape").unwrap();
        app.wait_for("text:pd.DataFrame").unwrap();
        drop(app);

        // Start typing as soon as completion is enabled, even if a diagnostic
        // request is already using the connection.
        let (mut app, _tmp) = prepare_python_notebook(sales_analysis(size));
        app.press_key("mod+o").unwrap();
        app.wait_for("text:analysis.ipynb").unwrap();
        app.wait_for("text:ty + Ruff").unwrap();
        app.press("id:source-3").unwrap();
        app.wait_for("id:editor").unwrap();
        complete(&mut app, "pd.DataFr", "DataFrame", "during-open");
        app.press_key("tab").unwrap();
        app.press_key("escape").unwrap();
        app.wait_for("text:pd.DataFrame").unwrap();
    }
}

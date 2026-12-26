use super::*;
use tokio::time::timeout;

#[tokio::test]
#[ignore = "requires MARIUS_TEST_PYTHON with ipykernel and local sockets"]
async fn live_python() {
    let launch = Launch {
        directory: std::env::current_dir().unwrap(),
        python: std::env::var_os("MARIUS_TEST_PYTHON").unwrap().into(),
    };
    let (client, mut events, worker) = session(launch);
    let task = tokio::spawn(worker);
    let mut next = async || {
        let event = timeout(Duration::from_secs(35), events.recv())
            .await
            .unwrap()
            .unwrap();
        if let Event::Failed(reason) = &event {
            panic!("{reason}")
        }
        event
    };
    assert!(matches!(next().await, Event::Ready));
    for (i, code) in [
        "x = 40; print('hello')",
        "x + 2",
        "1 / 0",
        "from IPython.display import display; display({'image/png': 'aGVsbG8='}, raw=True)",
        "import time; print('working', flush=True); time.sleep(15)",
        "x",
        "import pandas as pd; pd.DataFrame({'fruit':['apple', 'pear']})",
        "import plotly.graph_objects as go; go.Figure(go.Scatter(y=[1,2])).show()",
    ]
    .iter()
    .enumerate()
    {
        let id = CellId(i as u64);
        assert!(client.execute(Request {
            cell: id,
            code: code.to_string()
        }));
        assert!(matches!(next().await, Event::Started(cell) if cell == id));
        let mut outputs = Vec::new();
        loop {
            match next().await {
                Event::Output(cell, v) => {
                    assert_eq!(id, cell);
                    if i == 4 && v.0["text"] == "working\n" {
                        client.interrupt();
                    }
                    outputs.push(v.0);
                }
                Event::Finished(cell, count, outcome) => {
                    assert_eq!(
                        outcome,
                        match i {
                            2 => Outcome::Failed,
                            4 => Outcome::Interrupted,
                            _ => Outcome::Completed,
                        }
                    );
                    assert_eq!(cell, id);
                    assert_eq!(count, i + 1);
                    break;
                }
                other => panic!("{other:?}"),
            }
        }
        let result = outputs.last().unwrap();
        match i {
            0 => assert_eq!(result["text"], "hello\n"),
            1 => assert_eq!(result["data"]["text/plain"], "42"),
            2 => assert_eq!(result["ename"], "ZeroDivisionError"),
            3 => assert_eq!(result["data"]["image/png"], "aGVsbG8="),
            4 => assert_eq!(result["ename"], "KeyboardInterrupt"),
            5 => assert_eq!(result["data"]["text/plain"], "40"),
            6 => {
                let output = crate::notebook::Output(result.clone());
                assert!(output.has_table(), "{result}");
                assert_eq!(output.table().unwrap().rows[0][1], "apple");
            }
            _ => assert!(
                result["data"]["application/vnd.plotly.v1+json"]["data"].is_array(),
                "{result}"
            ),
        }
    }
    drop(client);
    timeout(Duration::from_secs(5), task)
        .await
        .unwrap()
        .unwrap();
}

async fn exercise_widgets(target: Target) {
    use serde_json::json;
    let (client, mut events, worker) = session(target);
    let task = tokio::spawn(worker);
    timeout(Duration::from_secs(40), async {
        let mut id = None;
        let mut label = None;
        let mut view = false;
        let mut observed = false;
        assert!(
            client.execute(Request {
                cell: CellId(1),
                code: r#"import ipywidgets as w
from IPython.display import display
slider=w.IntSlider(value=2)
label=w.Label(value="ready")
slider.observe(lambda e: setattr(label, 'value', str(e.new)),names='value')
out=w.Output()
def show(change):
    with out:
        print("callback", change.new, flush=True)
slider.observe(show, names="value")
display(slider,out)"#
                    .into()
            })
        );
        loop {
            match events.recv().await.unwrap() {
                Event::Widget(widget::Change::Open(key, state)) => {
                    if state["_model_name"] == "IntSliderModel" {
                        id = Some(key);
                    } else if state["_model_name"] == "LabelModel" {
                        label = Some(key);
                    }
                }
                Event::Output(_, out) => {
                    assert_ne!(out.0["output_type"], "error", "{:?}", out.0);
                    view |= out.0["data"]["application/vnd.jupyter.widget-view+json"]["model_id"]
                        .is_string();
                }
                Event::Finished(..) => {
                    assert!(view);
                    assert!(client.communicate(widget::update(
                        id.as_ref().unwrap(),
                        "value",
                        json!(9)
                    )));
                }
                Event::Widget(widget::Change::Update(key, patch))
                    if Some(&key) == label.as_ref() && patch["value"] == "9" =>
                {
                    observed = true;
                }
                Event::Widget(widget::Change::Append(_, out, _))
                    if out.0["text"]
                        .as_str()
                        .is_some_and(|s| s.contains("callback 9")) =>
                {
                    assert!(observed);
                    break;
                }
                Event::Failed(error) => panic!("{error}"),
                _ => {}
            }
        }
        client.close().await.unwrap();
        task.await.unwrap();
    })
    .await
    .unwrap();
}

#[tokio::test]
#[ignore = "requires ipykernel and ipywidgets"]
async fn kernelspec_and_widgets() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("kernel.json");
    let python = std::env::var("MARIUS_TEST_PYTHON").unwrap();
    std::fs::write(&path,serde_json::json!({"argv":[python,"-P","-m","ipykernel_launcher","-f","{connection_file}"],"language":"python","interrupt_mode":"message"}).to_string()).unwrap();
    exercise_widgets(Target::Installed(
        spec::Spec::read(&path).unwrap(),
        dir.path().into(),
    ))
    .await;
}

#[tokio::test]
#[ignore = "starts an authenticated loopback Jupyter Server"]
async fn server_and_widgets() {
    use std::process::Stdio;
    use tokio::process::Command;
    let dir = tempfile::tempdir().unwrap();
    let python = std::env::var_os("MARIUS_TEST_PYTHON").unwrap();
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let token = uuid::Uuid::new_v4().simple().to_string();
    let mut child = Command::new(&python)
        .args([
            "-I",
            "-m",
            "jupyter_server",
            "--no-browser",
            "--ServerApp.ip=127.0.0.1",
            "--ServerApp.base_url=/marius/",
            "--ServerApp.port_retries=0",
            "--ServerApp.log_level=ERROR",
        ])
        .arg(format!("--ServerApp.port={port}"))
        .env("JUPYTER_TOKEN", &token)
        .env("JUPYTER_CONFIG_DIR", dir.path())
        .env("JUPYTER_RUNTIME_DIR", dir.path())
        .current_dir(dir.path())
        .kill_on_drop(true)
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let server = remote::Server::new(&format!("http://127.0.0.1:{port}/marius"), &token).unwrap();
    let kernels = timeout(Duration::from_secs(22), async {
        loop {
            assert!(child.try_wait().unwrap().is_none());
            match server.kernels().await {
                Ok(specs) => break specs,
                Err(err)
                    if err
                        .downcast_ref::<reqwest::Error>()
                        .is_some_and(reqwest::Error::is_connect) =>
                {
                    tokio::time::sleep(Duration::from_millis(150)).await
                }
                Err(err) => panic!("{err:#}"),
            }
        }
    })
    .await
    .unwrap();
    let kernel = kernels.into_iter().find(|k| k.name == "python3").unwrap();
    exercise_widgets(Target::Remote(kernel)).await;
    let running: serde_json::Value = reqwest::Client::new()
        .get(format!("{}api/kernels", server.address()))
        .header("Authorization", format!("token {token}"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(running, serde_json::json!([]));
    child.kill().await.unwrap();
}

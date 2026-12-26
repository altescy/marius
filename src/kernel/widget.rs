use jupyter_protocol::{CommId, CommMsg, JupyterMessageContent as Content};
use serde_json::{Value, json};

#[derive(Debug, Clone)]
pub enum Change {
    Open(String, Value),
    Update(String, Value),
    Close(String),
    Append(String, crate::notebook::Output, bool),
}

impl Change {
    pub(super) fn read(content: &Content) -> Option<Self> {
        match content {
            Content::CommOpen(msg) if msg.target_name == "jupyter.widget" => Some(Self::Open(
                msg.comm_id.0.clone(),
                msg.data.get("state")?.clone(),
            )),
            Content::CommMsg(msg)
                if matches!(msg.data.get("method")?.as_str()?, "update" | "echo_update") =>
            {
                Some(Self::Update(
                    msg.comm_id.0.clone(),
                    msg.data.get("state")?.clone(),
                ))
            }
            Content::CommClose(msg) => Some(Self::Close(msg.comm_id.0.clone())),
            _ => None,
        }
    }
}

pub fn update(id: &str, property: &str, value: Value) -> CommMsg {
    CommMsg {
        comm_id: CommId(id.to_string()),
        data: json!({"method":"update","state":{(property):value},"buffer_paths":[]})
            .as_object()
            .unwrap()
            .clone(),
    }
}
pub fn click(id: &str) -> CommMsg {
    CommMsg {
        comm_id: CommId(id.to_string()),
        data: json!({"method":"custom","content":{"event":"click"}})
            .as_object()
            .unwrap()
            .clone(),
    }
}

// Output widgets temporarily claim IOPub messages by parent request ID.
// Their capture can begin and end while no code cell is running.
#[derive(Default)]
pub(super) struct Captures {
    models: std::collections::HashMap<String, (String, bool)>,
}

impl Captures {
    pub fn route(
        &mut self,
        message: &jupyter_protocol::JupyterMessage,
    ) -> anyhow::Result<Option<Change>> {
        if let Some(change) = Change::read(&message.content) {
            match &change {
                Change::Open(id, state) if state["_model_name"] == "OutputModel" => {
                    self.models.insert(
                        id.clone(),
                        (state["msg_id"].as_str().unwrap_or_default().into(), false),
                    );
                }
                Change::Update(id, state) => {
                    if let Some((parent, _)) = self.models.get_mut(id)
                        && let Some(msg_id) = state["msg_id"].as_str()
                    {
                        *parent = msg_id.to_owned();
                    }
                }
                Change::Close(id) => {
                    self.models.remove(id);
                }
                _ => {}
            }
            return Ok(Some(change));
        }
        let Some(parent) = message.parent_header.as_ref() else {
            return Ok(None);
        };
        let Some((id, (_, clear))) = self
            .models
            .iter_mut()
            .find(|(_, (msg_id, _))| !msg_id.is_empty() && *msg_id == parent.msg_id)
        else {
            return Ok(None);
        };
        if let Content::ClearOutput(reset) = &message.content {
            *clear = reset.wait;
            return Ok(Some(Change::Update(
                id.clone(),
                if reset.wait {
                    json!({})
                } else {
                    json!({"outputs":[]})
                },
            )));
        }
        Ok(super::response::output(message.content.clone())?
            .map(|out| Change::Append(id.clone(), out, std::mem::take(clear))))
    }
}

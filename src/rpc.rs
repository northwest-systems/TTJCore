use crate::{PROTOCOL_VERSION, store::Store, supported_protocol};
use serde_json::{Value, json};
use std::path::Path;

fn failure(protocol: &str, id: Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc":"2.0","protocol":protocol,"id":id,"error":{"code":code,"message":message}})
}
pub async fn dispatch(store: &Store, wire: &str) -> Option<Value> {
    dispatch_with_home(store, None, wire).await
}
pub async fn dispatch_with_home(store: &Store, home: Option<&Path>, wire: &str) -> Option<Value> {
    let request: Value = match serde_json::from_str(wire) {
        Ok(v) => v,
        Err(_) => {
            return Some(failure(
                PROTOCOL_VERSION,
                Value::Null,
                -32700,
                "Parse error",
            ));
        }
    };
    let requests = if let Some(batch) = request.as_array() {
        if batch.is_empty() {
            return Some(failure(
                PROTOCOL_VERSION,
                Value::Null,
                -32600,
                "Invalid Request",
            ));
        }
        batch.clone()
    } else {
        vec![request.clone()]
    };
    let mut responses = vec![];
    for request in requests {
        let id = request.get("id").cloned().unwrap_or(Value::Null);
        let version = request["protocol"].as_str().and_then(supported_protocol);
        let valid_id = id.is_null() || id.is_string() || id.is_number();
        if !request.is_object()
            || request["jsonrpc"] != "2.0"
            || !request["method"].is_string()
            || !valid_id
        {
            responses.push(failure(
                version.unwrap_or(PROTOCOL_VERSION),
                Value::Null,
                -32600,
                "Invalid Request",
            ));
            continue;
        }
        let notification = request.get("id").is_none();
        let response = if let Some(version) = version {
            match store
                .call_with_home(
                    request["method"].as_str().unwrap(),
                    request.get("params").cloned().unwrap_or(json!({})),
                    home,
                )
                .await
            {
                Ok(result) => json!({"jsonrpc":"2.0","protocol":version,"id":id,"result":result}),
                Err(e) => failure(version, id, e.code, &e.message),
            }
        } else {
            failure(PROTOCOL_VERSION, id, -32602, "Unsupported TTJ RPC protocol")
        };
        if !notification {
            responses.push(response);
        }
    }
    if request.is_array() {
        if responses.is_empty() {
            None
        } else {
            Some(Value::Array(responses))
        }
    } else {
        responses.pop()
    }
}

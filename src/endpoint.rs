use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use laravel::http::{IntoResponse, Json, Redirect, Request, Response};
use laravel::url::InvalidSignature;
use laravel::validation::InvalidInput;
use serde_json::{Map, Value, json};

use crate::TableRequest;
use crate::definition::TableRegistry;
use crate::editable::is_blank;

const ALL_ROWS: &str = "*";
const MAXIMUM_IDS: usize = 1000;
const SIGNED_EXPORT_PARAMETERS: [&str; 4] = ["table", "params", "expires", "signature"];

pub(crate) struct BulkSubmission {
    pub(crate) action: String,
    pub(crate) ids: Vec<Value>,
    pub(crate) all_rows: bool,
    pub(crate) state: Option<String>,
    pub(crate) choice: Option<Value>,
    pub(crate) query: TableRequest,
}

impl BulkSubmission {
    pub(crate) const fn selects_all_rows(&self) -> bool {
        self.all_rows
    }
}

pub(crate) struct ReorderSubmission {
    pub(crate) id: String,
    pub(crate) to: String,
}

pub(crate) struct CellSubmission {
    pub(crate) id: Value,
    pub(crate) column: String,
    pub(crate) value: Value,
}

pub async fn bulk_action(mut request: Request) -> laravel::Result<Response> {
    request
        .validate_signature(&[])
        .map_err(|invalid| laravel::Error::new(403, invalid))?;

    request.load_input().await?;

    let input: Map<String, Value> = request.parse()?;
    let (ids, state) = validated_input(&input)?;

    let query = TableRequest::from_request(&request);
    let (name, parameters) = signed_table(&query)?;

    let registry = laravel::resolve::<TableRegistry>().await?;
    let table = registry.table(&name).ok_or_else(|| laravel::abort(404))?;

    let submission = BulkSubmission {
        action: query.text("action").unwrap_or_default().to_owned(),
        all_rows: matches!(
            input.get("ids"),
            Some(Value::Array(ids)) if matches!(ids.as_slice(), [Value::String(id)] if id == ALL_ROWS)
        ),
        ids,
        state,
        choice: input.get("choice").cloned(),
        query,
    };

    table.perform(&request, parameters, submission).await?;

    if request.expects_json() {
        return Ok(Json(json!({ "performed": true })).into_response());
    }

    Ok(Redirect::back().into_response())
}

pub async fn reorder(mut request: Request) -> laravel::Result<Response> {
    request
        .validate_signature(&[])
        .map_err(|invalid| laravel::Error::new(403, invalid))?;

    request.load_input().await?;

    let input: Map<String, Value> = request.parse()?;
    let submission = validated_reorder(&input)?;

    let query = TableRequest::from_request(&request);
    let (name, parameters) = signed_table(&query)?;

    let registry = laravel::resolve::<TableRegistry>().await?;
    let table = registry.table(&name).ok_or_else(|| laravel::abort(404))?;

    table.reorder(&request, parameters, submission).await?;

    if request.expects_json() {
        return Ok(Json(json!({ "reordered": true })).into_response());
    }

    Ok(Redirect::back().into_response())
}

pub async fn update_cell(mut request: Request) -> laravel::Result<Response> {
    request
        .validate_signature(&[])
        .map_err(|invalid| laravel::Error::new(403, invalid))?;

    request.load_input().await?;

    let input: Map<String, Value> = request.parse()?;
    let submission = validated_cell(&input)?;

    let query = TableRequest::from_request(&request);
    let (name, parameters) = signed_table(&query)?;

    let registry = laravel::resolve::<TableRegistry>().await?;
    let table = registry.table(&name).ok_or_else(|| laravel::abort(404))?;

    let result = table.update_cell(&request, parameters, submission).await?;

    if request.expects_json() {
        let mut body = Map::new();
        body.insert("updated".to_owned(), Value::Bool(true));
        body.extend(result);

        return Ok(Json(Value::Object(body)).into_response());
    }

    Ok(Redirect::back().into_response())
}

pub async fn update_cells(mut request: Request) -> laravel::Result<Response> {
    request
        .validate_signature(&[])
        .map_err(|invalid| laravel::Error::new(403, invalid))?;

    request.load_input().await?;

    let registry = laravel::resolve::<TableRegistry>().await?;

    let input: Map<String, Value> = request.parse()?;
    let changes = validated_changes(&input, registry.inline_edit_batch_limit())?;

    let query = TableRequest::from_request(&request);
    let (name, parameters) = signed_table(&query)?;

    let table = registry.table(&name).ok_or_else(|| laravel::abort(404))?;

    let cells = table.update_cells(&request, parameters, changes).await?;

    if request.expects_json() {
        return Ok(Json(json!({ "updated": true, "cells": cells })).into_response());
    }

    Ok(Redirect::back().into_response())
}

pub async fn export(request: Request) -> laravel::Result<Response> {
    validate_export_signature(&request).map_err(|invalid| laravel::Error::new(403, invalid))?;

    let query = TableRequest::from_request(&request);
    let (name, parameters) = signed_table(&query)?;

    let registry = laravel::resolve::<TableRegistry>().await?;
    let table = registry.table(&name).ok_or_else(|| laravel::abort(404))?;

    table.export(&request, parameters).await
}

fn validate_export_signature(request: &Request) -> Result<(), InvalidSignature> {
    let unsigned: Vec<String> =
        form_urlencoded::parse(request.uri().query().unwrap_or_default().as_bytes())
            .map(|(name, _)| name.into_owned())
            .filter(|name| !SIGNED_EXPORT_PARAMETERS.contains(&name.as_str()))
            .collect();

    request.validate_signature(&unsigned)
}

fn signed_table(query: &TableRequest) -> laravel::Result<(String, Map<String, Value>)> {
    let name = query
        .text("table")
        .and_then(decode_text)
        .ok_or_else(|| laravel::abort(404))?;

    let parameters = match query.value("params") {
        None => Map::new(),
        Some(Value::String(encoded)) => {
            decode_parameters(encoded).ok_or_else(|| laravel::abort(404))?
        }
        Some(_) => return Err(laravel::abort(404)),
    };

    Ok((name, parameters))
}

fn validated_input(input: &Map<String, Value>) -> laravel::Result<(Vec<Value>, Option<String>)> {
    let mut errors = InvalidInput::new();

    let ids = match input.get("ids") {
        Some(Value::Array(ids)) => Some(ids.clone()),
        Some(Value::Object(ids)) => Some(ids.values().cloned().collect()),
        None | Some(Value::Null) => Some(Vec::new()),
        Some(Value::String(id)) if id.is_empty() => Some(Vec::new()),
        Some(_) => None,
    };

    match &ids {
        None => {
            errors.add("ids", "The ids field must be an array.");
        }
        Some(ids) if ids.is_empty() => {
            errors.add("ids", "The ids field is required.");
        }
        Some(ids) if ids.len() > MAXIMUM_IDS => {
            errors.add(
                "ids",
                format!("The ids field must not have more than {MAXIMUM_IDS} items."),
            );
        }
        Some(ids)
            if ids
                .iter()
                .any(|id| !matches!(id, Value::String(_) | Value::Number(_))) =>
        {
            errors.add("ids", "The ids field must hold row keys.");
        }
        Some(_) => {}
    }

    let state = match input.get("state") {
        None => None,
        Some(Value::Null) => Some(String::new()),
        Some(Value::String(state)) => Some(state.clone()),
        Some(_) => {
            errors.add("state", "The state field must be a string.");
            None
        }
    };

    match ids {
        Some(ids) if errors.is_empty() => Ok((ids, state)),
        _ => Err(errors.into()),
    }
}

fn validated_reorder(input: &Map<String, Value>) -> laravel::Result<ReorderSubmission> {
    let mut errors = InvalidInput::new();

    let id = row_key_input(input, "id", &mut errors);
    let to = row_key_input(input, "to", &mut errors);

    match (id, to) {
        (Some(id), Some(to)) if errors.is_empty() => Ok(ReorderSubmission { id, to }),
        _ => Err(errors.into()),
    }
}

fn validated_cell(input: &Map<String, Value>) -> laravel::Result<CellSubmission> {
    let mut errors = InvalidInput::new();

    let id = cell_key_input(input, "id", "id", &mut errors);
    let column = column_input(input, "column", "column", &mut errors);

    if !input.contains_key("value") {
        errors.add("value", "The value field must be present.");
    }

    match (id, column) {
        (Some(id), Some(column)) if errors.is_empty() => Ok(CellSubmission {
            id,
            column,
            value: input.get("value").cloned().unwrap_or(Value::Null),
        }),
        _ => Err(errors.into()),
    }
}

fn validated_changes(
    input: &Map<String, Value>,
    limit: usize,
) -> laravel::Result<Vec<CellSubmission>> {
    let mut errors = InvalidInput::new();

    let changes = match input.get("changes").unwrap_or(&Value::Null) {
        value if is_missing(value) => {
            errors.add("changes", "The changes field is required.");
            Vec::new()
        }
        Value::Array(changes) => changes.clone(),
        Value::Object(_) => {
            errors.add("changes", "The changes field must be a list.");
            Vec::new()
        }
        _ => {
            errors.add("changes", "The changes field must be an array.");
            Vec::new()
        }
    };

    if changes.len() > limit {
        errors.add(
            "changes",
            format!("The changes field must not have more than {limit} items."),
        );
    }

    let mut submissions = Vec::new();

    for (index, change) in changes.iter().enumerate() {
        let attribute = format!("changes.{index}");

        let Value::Object(change) = change else {
            errors.add(attribute.clone(), non_object_message(&attribute, change));
            continue;
        };

        let id = cell_key_input(change, "id", &format!("{attribute}.id"), &mut errors);
        let column = column_input(
            change,
            "column",
            &format!("{attribute}.column"),
            &mut errors,
        );

        if !change.contains_key("value") {
            errors.add(
                format!("{attribute}.value"),
                format!("The {attribute}.value field must be present."),
            );
        }

        if let (Some(id), Some(column)) = (id, column) {
            submissions.push(CellSubmission {
                id,
                column,
                value: change.get("value").cloned().unwrap_or(Value::Null),
            });
        }
    }

    if errors.is_empty() {
        return Ok(submissions);
    }

    Err(errors.into())
}

fn non_object_message(attribute: &str, value: &Value) -> String {
    if is_missing(value) {
        return format!("The {attribute} field is required.");
    }

    format!("The {attribute} field must be an array.")
}

fn cell_key_input(
    input: &Map<String, Value>,
    attribute: &str,
    field: &str,
    errors: &mut InvalidInput,
) -> Option<Value> {
    let value = input.get(attribute).unwrap_or(&Value::Null);

    if is_missing(value) {
        errors.add(field, format!("The {field} field is required."));
        return None;
    }

    match value {
        Value::String(_) => Some(value.clone()),
        Value::Number(number) if number.is_i64() => Some(value.clone()),
        _ => {
            errors.add(field, format!("The {field} field must be a key."));
            None
        }
    }
}

fn column_input(
    input: &Map<String, Value>,
    attribute: &str,
    field: &str,
    errors: &mut InvalidInput,
) -> Option<String> {
    let value = input.get(attribute).unwrap_or(&Value::Null);

    if is_missing(value) {
        errors.add(field, format!("The {field} field is required."));
        return None;
    }

    match value {
        Value::String(column) => Some(column.clone()),
        _ => {
            errors.add(field, format!("The {field} field must be a string."));
            None
        }
    }
}

fn is_missing(value: &Value) -> bool {
    is_blank(value) || value.as_object().is_some_and(Map::is_empty)
}

fn row_key_input(
    input: &Map<String, Value>,
    attribute: &str,
    errors: &mut InvalidInput,
) -> Option<String> {
    cell_key_input(input, attribute, attribute, errors).map(|key| match key {
        Value::String(text) => text,
        other => other.to_string(),
    })
}

pub(crate) fn decode_text(encoded: &str) -> Option<String> {
    STANDARD
        .decode(encoded)
        .ok()
        .and_then(|bytes| String::from_utf8(bytes).ok())
}

pub(crate) fn encode_text(text: &str) -> String {
    STANDARD.encode(text)
}

pub(crate) fn decode_parameters(encoded: &str) -> Option<Map<String, Value>> {
    match serde_json::from_str::<Value>(&decode_text(encoded)?).ok()? {
        Value::Object(parameters) => Some(parameters),
        Value::Array(parameters) if parameters.is_empty() => Some(Map::new()),
        _ => None,
    }
}

pub(crate) fn encode_parameters(parameters: &Map<String, Value>) -> String {
    encode_text(&Value::Object(parameters.clone()).to_string())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{decode_parameters, encode_parameters};

    #[test]
    fn it_round_trips_parameters_and_refuses_anything_else() {
        let parameters = json!({ "category": "office", "id": 3 });
        let encoded = encode_parameters(parameters.as_object().unwrap());

        assert_eq!(
            decode_parameters(&encoded).map(serde_json::Value::Object),
            Some(parameters)
        );
        assert_eq!(decode_parameters("W10="), Some(serde_json::Map::new()));
        assert_eq!(decode_parameters("not-base64-json!"), None);
        assert_eq!(decode_parameters("WzFd"), None);
        assert_eq!(decode_parameters("Im9mZmljZSI="), None);
    }
}

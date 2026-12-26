//! Commands for a board's definition (#219): read it with the field
//! catalogue and its versions, set a new version.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use ulb_bundle_board::axis::{self, AxisError, MAX_CONDITIONS, NO_VALUE};

use super::KEY;
use super::commands::{require_manager, space_schema};
use super::definition::{AxisDef, Condition, Definition, definition_of, shape};
use super::view::{self, ensure, items_of, lock};
use super::{Board, BoardDefinition};
use crate::registry::fields::{self, FieldValue};
use crate::registry::{Call, Command, CommandFuture, CommandSpace, Method, ShowsNoPersons, SpaceOf, to_json};
use crate::spaces::{Space, require_visible};

fn refused(error: &AxisError) -> laravel::Error {
    laravel::abort_with(422, error.to_string())
}

fn definition_schema() -> Value {
    let key = json!({ "type": ["string", "null"], "maxLength": 200 });
    space_schema(
        json!({
            "axis": {
                "type": ["object", "null"],
                "description": "The column axis; null for columns set up by hand.",
                "properties": {
                    "fields": {
                        "type": "array", "minItems": 1, "maxItems": axis::MAX_FIELDS,
                        "items": { "type": "string" },
                        "description": "Keys of the field catalogue (board.definition.show), one field or a tuple",
                    },
                    "mode": { "type": "string", "enum": ["all", "manual"], "description": "Every value, or the subset" },
                    "subset": {
                        "type": "array", "maxItems": axis::MAX_COLUMNS,
                        "items": { "type": "array", "items": key },
                        "description": "Mode manual: the column keys in order, one value key per field, null for no value",
                    },
                },
                "required": ["fields"],
                "additionalProperties": false,
            },
            "filter": {
                "type": "array", "maxItems": MAX_CONDITIONS,
                "description": "Cards pass when for every condition they have one of its values",
                "items": {
                    "type": "object",
                    "properties": {
                        "field": { "type": "string" },
                        "values": { "type": "array", "items": key },
                    },
                    "required": ["field", "values"],
                    "additionalProperties": false,
                },
            },
        }),
        &[],
    )
}

inventory::submit! {
    Command {
        bundle: KEY, name: "board.definition.show", method: Method::Get,
        path: "/api/board/spaces/{space_id}/definition", status: 200,
        description: "The definition of a space's board: column axis (fields, mode all or manual, subset) and \
            filter, its version and past versions, and the field catalogue with the values each field has on \
            this board. 404 if the caller may not see the space.",
        input_schema: || space_schema(json!({}), &[]), run: show_definition,
    }
}
inventory::submit! { CommandSpace { command: "board.definition.show", space: SpaceOf::Path } }
inventory::submit! {
    ShowsNoPersons { command: "board.definition.show", reason: "fields, values and version times, no author (#219)" }
}

inventory::submit! {
    Command {
        bundle: KEY, name: "board.definition.update", method: Method::Put,
        path: "/api/board/spaces/{space_id}/definition", status: 200,
        description: "Sets a new version of a space's board definition. With an axis the columns come from field \
            values: mode all shows every value (a new value adds its column), mode manual the subset (a value \
            outside it gets a column marked \"nicht ausgewählt\"). 1 to 3 fields, at most 100 columns, at most \
            10 filter conditions (422 with the reason). Without an axis the columns set up by hand come back. \
            Needs spaces.manage on the space's team (403).",
        input_schema: definition_schema, run: update_definition,
    }
}
inventory::submit! { CommandSpace { command: "board.definition.update", space: SpaceOf::Path } }

/// A value of a field on this board.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
struct ValueView {
    key: Option<String>,
    label: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
struct FieldView {
    key: &'static str,
    label: &'static str,
    multi: bool,
    values: Vec<ValueView>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
struct VersionView {
    version: i32,
    at: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
struct DefinitionView {
    version: i32,
    definition: Definition,
    fields: Vec<FieldView>,
    history: Vec<VersionView>,
}

/// Every field of the catalogue with its options and the values the
/// cards of `space` have, then "Ohne Wert".
async fn catalogue(space: &Space) -> laravel::Result<Vec<FieldView>> {
    let ids: Vec<u64> = items_of(space).await?.iter().map(|item| item.id).collect();
    let mut views = Vec::new();
    for field in fields::fields() {
        let mut values: BTreeMap<String, String> = BTreeMap::new();
        let mut order: Vec<String> = Vec::new();
        let options = (field.options)(space.team_id).await?;
        let occurring: Vec<FieldValue> = (field.values)(&ids).await?.into_values().flatten().collect();
        let mut rest = occurring;
        rest.sort_by(|a, b| a.key.cmp(&b.key));
        for FieldValue { key, label } in options.into_iter().chain(rest) {
            if let std::collections::btree_map::Entry::Vacant(slot) = values.entry(key) {
                order.push(slot.key().clone());
                slot.insert(label);
            }
        }
        let mut list: Vec<ValueView> = order
            .into_iter()
            .map(|key| ValueView {
                label: values.get(&key).cloned().unwrap_or_default(),
                key: Some(key),
            })
            .collect();
        list.push(ValueView {
            key: None,
            label: NO_VALUE.to_owned(),
        });
        views.push(FieldView {
            key: field.key,
            label: field.label,
            multi: field.multi,
            values: list,
        });
    }
    Ok(views)
}

fn show_definition(call: Call) -> CommandFuture {
    Box::pin(async move {
        let space = require_visible(call.user.id, call.id("space_id")?).await?;
        let board = ensure(&space).await?;
        let history = BoardDefinition::query()
            .filter(BoardDefinition::board_id.eq(board.id))
            .order_by(BoardDefinition::version.desc())
            .limit(50)
            .get()
            .await?
            .into_iter()
            .map(|row| VersionView {
                version: row.version,
                at: row.created_at.to_string(),
            })
            .collect();
        to_json(DefinitionView {
            version: board.definition_version,
            definition: definition_of(&board),
            fields: catalogue(&space).await?,
            history,
        })
    })
}

#[derive(Debug, Deserialize)]
struct DefinitionInput {
    #[serde(default)]
    axis: Option<AxisDef>,
    #[serde(default)]
    filter: Vec<Condition>,
}

/// Checks `definition` against the catalogue.
fn check(definition: &Definition) -> Result<(), AxisError> {
    let known: Vec<&str> = fields::fields().iter().map(|field| field.key).collect();
    if let Some(axis) = &definition.axis {
        axis::check_axis(&axis.fields, &axis.mode(), &known)?;
    }
    if definition.filter.len() > MAX_CONDITIONS {
        return Err(AxisError::Filter);
    }
    for condition in &definition.filter {
        if !known.contains(&condition.field.as_str()) {
            return Err(AxisError::UnknownField(condition.field.clone()));
        }
    }
    Ok(())
}

fn update_definition(call: Call) -> CommandFuture {
    Box::pin(async move {
        let space = require_visible(call.user.id, call.id("space_id")?).await?;
        require_manager(&call.user, &space).await?;
        let input: DefinitionInput = call.input()?;
        let mut definition = Definition {
            axis: input.axis,
            filter: input.filter,
        };
        if let Some(axis) = definition.axis.as_mut()
            && axis.mode == super::definition::ModeKey::All
        {
            axis.subset.clear();
        }
        check(&definition).map_err(|error| refused(&error))?;
        let board = ensure(&space).await?;
        let user = call.user.id;
        laravel::db::transaction(async |_| {
            let board: Board = lock(&board).await?;
            if definition.axis.is_some() {
                let shaped = shape(&definition, space.team_id, items_of(&space).await?).await?;
                let width = shaped.derived.as_ref().map_or(0, Vec::len);
                axis::check_width(width).map_err(|error| refused(&error))?;
            }
            store_definition(&board, &definition, Some(user)).await?;
            Ok::<_, laravel::Error>(())
        })
        .await?;
        to_json(view::view(&call.user, &space).await?)
    })
}

/// Stores `definition` as the next version of `board`'s definition, set by `user`.
///
/// # Errors
///
/// A database error.
pub(super) async fn store_definition(board: &Board, definition: &Definition, user: Option<u64>) -> laravel::Result<()> {
    let text = serde_json::to_string(definition).map_err(|error| laravel::abort_with(500, error.to_string()))?;
    let version = board.definition_version + 1;
    let mut row = board.clone();
    laravel::model::update!(row {
        definition: Some(text.clone()),
        definition_version: version
    })
    .await?;
    laravel::model::create!(BoardDefinition {
        board_id: board.id,
        version: version,
        definition: text,
        user_id: user
    })
    .await?;
    Ok(())
}

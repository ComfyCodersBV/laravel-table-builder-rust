use serde_json::Value;

pub const TRANSLATIONS_PROP: &str = "vue_table_builder_table_translations";

const ENGLISH: &str = include_str!("../resources/lang/en/table.json");

#[must_use]
pub fn translations() -> Value {
    serde_json::from_str(ENGLISH).unwrap_or(Value::Null)
}

#[cfg(test)]
mod tests {
    use super::translations;

    #[test]
    fn it_ships_the_english_pagination_strings() {
        assert_eq!(
            translations()["pagination"]["showing"],
            "Showing :from to :to of :total results"
        );
    }
}

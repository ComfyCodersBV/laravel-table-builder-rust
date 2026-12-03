use serde_json::Value;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
enum Classes {
    #[default]
    None,
    Text(String),
    List(Vec<String>),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[must_use]
pub struct RowClass(Classes);

impl RowClass {
    pub fn none() -> Self {
        Self(Classes::None)
    }

    pub fn list(classes: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self(Classes::List(classes.into_iter().map(Into::into).collect()))
    }

    pub fn when(self, class: impl Into<String>, condition: bool) -> Self {
        let mut classes = match self.0 {
            Classes::None => Vec::new(),
            Classes::Text(text) => vec![text],
            Classes::List(classes) => classes,
        };

        if condition {
            classes.push(class.into());
        }

        Self(Classes::List(classes))
    }

    pub(crate) fn into_value(self) -> Option<Value> {
        match self.0 {
            Classes::None => None,
            Classes::Text(text) if text.is_empty() || text == "0" => None,
            Classes::Text(text) => Some(Value::String(text)),
            Classes::List(classes) => {
                let classes: Vec<Value> = classes
                    .into_iter()
                    .filter(|class| !class.is_empty())
                    .map(Value::String)
                    .collect();

                (!classes.is_empty()).then_some(Value::Array(classes))
            }
        }
    }
}

impl From<&str> for RowClass {
    fn from(class: &str) -> Self {
        Self(Classes::Text(class.to_owned()))
    }
}

impl From<String> for RowClass {
    fn from(class: String) -> Self {
        Self(Classes::Text(class))
    }
}

impl<S: Into<String>> From<Option<S>> for RowClass {
    fn from(class: Option<S>) -> Self {
        class.map_or_else(Self::none, |class| Self(Classes::Text(class.into())))
    }
}

impl<S: Into<String>> From<Vec<S>> for RowClass {
    fn from(classes: Vec<S>) -> Self {
        Self::list(classes)
    }
}

impl<S: Into<String>, const N: usize> From<[S; N]> for RowClass {
    fn from(classes: [S; N]) -> Self {
        Self::list(classes)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::RowClass;

    #[test]
    fn empty_class_names_and_false_conditions_are_dropped() {
        assert_eq!(
            RowClass::list(["", "font-semibold", "0"])
                .when("opacity-60", false)
                .when("text-red-600", true)
                .into_value(),
            Some(json!(["font-semibold", "0", "text-red-600"]))
        );
    }

    #[test]
    fn a_row_without_classes_gets_none() {
        assert_eq!(RowClass::from("").into_value(), None);
        assert_eq!(RowClass::from("0").into_value(), None);
        assert_eq!(RowClass::from(None::<String>).into_value(), None);
        assert_eq!(RowClass::list([""]).when("muted", false).into_value(), None);
        assert_eq!(RowClass::from("muted").into_value(), Some(json!("muted")));
    }
}

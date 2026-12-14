use std::borrow::Cow;
use std::sync::Arc;

use laravel::db::{self, Builder, Condition, Expr, IntoExpr, col};
use laravel::str::Str;
use laravel::time::tz::TimeZone;
use laravel::time::{Weekday, ZonedDateTime};
use serde_json::{Map, Value, json};

use crate::date::{
    DateRangePreset, day_after, is_start_of_day, start_of_day, stored_moment, valid_date,
};
use crate::scope::ColumnScope;
use crate::search::PHP_TRIMMED_CHARACTERS;
use crate::{Error, Result};

type Callback = Arc<dyn Fn(Builder, &str, &[String]) -> Builder + Send + Sync>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ValueType {
    Text,
    Integer,
    Boolean,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OptionValue {
    text: String,
    value_type: ValueType,
}

impl From<&str> for OptionValue {
    fn from(text: &str) -> Self {
        Self {
            text: text.to_owned(),
            value_type: ValueType::Text,
        }
    }
}

impl From<String> for OptionValue {
    fn from(text: String) -> Self {
        Self {
            text,
            value_type: ValueType::Text,
        }
    }
}

impl From<Cow<'_, str>> for OptionValue {
    fn from(text: Cow<'_, str>) -> Self {
        Self::from(text.into_owned())
    }
}

impl From<char> for OptionValue {
    fn from(character: char) -> Self {
        Self::from(character.to_string())
    }
}

impl From<&String> for OptionValue {
    fn from(text: &String) -> Self {
        Self::from(text.as_str())
    }
}

impl From<bool> for OptionValue {
    fn from(value: bool) -> Self {
        Self {
            text: if value { "1" } else { "0" }.to_owned(),
            value_type: ValueType::Boolean,
        }
    }
}

macro_rules! integer_option_values {
    ($($integer:ty),*) => {
        $(
            impl From<$integer> for OptionValue {
                fn from(value: $integer) -> Self {
                    Self {
                        text: value.to_string(),
                        value_type: ValueType::Integer,
                    }
                }
            }
        )*
    };
}

integer_option_values!(i8, i16, i32, i64, isize, u8, u16, u32, u64, usize);

#[derive(Clone)]
struct DateOptions {
    is_range: bool,
    column: Option<String>,
    end_column: Option<String>,
    timezone: Option<String>,
    presets: Vec<DateRangePreset>,
    default_from: Option<String>,
    default_to: Option<String>,
    default_preset: Option<String>,
    week_start: Weekday,
    date_only: bool,
}

impl Default for DateOptions {
    fn default() -> Self {
        Self {
            is_range: false,
            column: None,
            end_column: None,
            timezone: None,
            presets: Vec::new(),
            default_from: None,
            default_to: None,
            default_preset: None,
            week_start: Weekday::Monday,
            date_only: false,
        }
    }
}

#[derive(Clone)]
enum Kind {
    Select(Vec<(String, String)>, ValueType, Option<Callback>),
    Text,
    Date(DateOptions),
}

#[derive(Clone)]
#[must_use]
pub struct Filter {
    pub(crate) key: String,
    label: String,
    kind: Kind,
    default_value: Option<String>,
    no_filter_option: bool,
    no_filter_option_label: String,
    multiple: bool,
    select_presets: Vec<(String, Vec<String>)>,
}

impl Filter {
    fn new(key: impl Into<String>, kind: Kind, no_filter_option: bool) -> Self {
        let key = key.into();

        Self {
            label: key.headline(),
            key,
            kind,
            default_value: None,
            no_filter_option,
            no_filter_option_label: "-".to_owned(),
            multiple: false,
            select_presets: Vec::new(),
        }
    }

    pub fn select<K, L>(key: impl Into<String>, options: impl IntoIterator<Item = (K, L)>) -> Self
    where
        K: Into<OptionValue>,
        L: Into<String>,
    {
        let (options, value_type) = collect(options);

        Self::new(key, Kind::Select(options, value_type, None), true)
    }

    pub fn text(key: impl Into<String>) -> Self {
        Self::new(key, Kind::Text, false)
    }

    pub fn date(key: impl Into<String>) -> Self {
        Self::new(key, Kind::Date(DateOptions::default()), false)
    }

    pub fn date_range(key: impl Into<String>) -> Self {
        let options = DateOptions {
            is_range: true,
            ..DateOptions::default()
        };

        Self::new(key, Kind::Date(options), false)
    }

    pub fn callback<K, L>(
        key: impl Into<String>,
        options: impl IntoIterator<Item = (K, L)>,
        callback: impl Fn(Builder, &str) -> Builder + Send + Sync + 'static,
    ) -> Self
    where
        K: Into<OptionValue>,
        L: Into<String>,
    {
        Self::with_callback(key, options, move |query, value, _| callback(query, value))
    }

    pub fn multiple_callback<K, L>(
        key: impl Into<String>,
        options: impl IntoIterator<Item = (K, L)>,
        callback: impl Fn(Builder, &str, &[String]) -> Builder + Send + Sync + 'static,
    ) -> Self
    where
        K: Into<OptionValue>,
        L: Into<String>,
    {
        Self::with_callback(key, options, callback).multiple(true)
    }

    fn with_callback<K, L>(
        key: impl Into<String>,
        options: impl IntoIterator<Item = (K, L)>,
        callback: impl Fn(Builder, &str, &[String]) -> Builder + Send + Sync + 'static,
    ) -> Self
    where
        K: Into<OptionValue>,
        L: Into<String>,
    {
        let (options, value_type) = collect(options);

        Self::new(
            key,
            Kind::Select(options, value_type, Some(Arc::new(callback))),
            true,
        )
    }

    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }

    pub fn default_value(mut self, value: impl Into<String>) -> Self {
        self.default_value = Some(value.into());
        self
    }

    pub fn without_no_filter_option(mut self) -> Self {
        self.no_filter_option = false;
        self
    }

    pub fn no_filter_option_label(mut self, label: impl Into<String>) -> Self {
        self.no_filter_option_label = label.into();
        self
    }

    pub fn multiple(mut self, multiple: bool) -> Self {
        if matches!(self.kind, Kind::Select(..)) {
            self.multiple = multiple;
        }

        self
    }

    pub fn select_presets<L, I, V>(mut self, presets: impl IntoIterator<Item = (L, I)>) -> Self
    where
        L: Into<String>,
        I: IntoIterator<Item = V>,
        V: Into<OptionValue>,
    {
        if !matches!(self.kind, Kind::Select(..)) {
            return self;
        }

        for (label, values) in presets {
            let label = label.into();
            let mut unique: Vec<String> = Vec::new();

            for value in values {
                let value: OptionValue = value.into();

                if !unique.contains(&value.text) {
                    unique.push(value.text);
                }
            }

            match self
                .select_presets
                .iter_mut()
                .find(|preset| preset.0 == label)
            {
                Some((_, existing)) => *existing = unique,
                None => self.select_presets.push((label, unique)),
            }
        }

        self
    }

    pub fn column(self, column: impl Into<String>) -> Self {
        self.with_date_options(|options| options.column = Some(column.into()))
    }

    pub fn date_only(self, date_only: bool) -> Self {
        self.with_date_options(|options| options.date_only = date_only)
    }

    pub fn end_column(self, column: impl Into<String>) -> Self {
        self.with_date_range_options(|options| options.end_column = Some(column.into()))
    }

    pub fn timezone(self, timezone: impl Into<String>) -> Self {
        self.with_date_options(|options| options.timezone = Some(timezone.into()))
    }

    pub fn presets(self, presets: impl IntoIterator<Item = DateRangePreset>) -> Self {
        let mut unique: Vec<DateRangePreset> = Vec::new();

        for preset in presets {
            match unique
                .iter_mut()
                .find(|existing| existing.key == preset.key)
            {
                Some(existing) => *existing = preset,
                None => unique.push(preset),
            }
        }

        self.with_date_range_options(|options| options.presets = unique)
    }

    pub fn default_from(self, date: impl Into<String>) -> Self {
        self.with_date_range_options(|options| options.default_from = Some(date.into()))
    }

    pub fn default_to(self, date: impl Into<String>) -> Self {
        self.with_date_range_options(|options| options.default_to = Some(date.into()))
    }

    pub fn default_preset(self, key: impl Into<String>) -> Self {
        self.with_date_range_options(|options| options.default_preset = Some(key.into()))
    }

    pub fn week_start(self, weekday: Weekday) -> Self {
        self.with_date_range_options(|options| options.week_start = weekday)
    }

    fn with_date_options(mut self, change: impl FnOnce(&mut DateOptions)) -> Self {
        if let Kind::Date(options) = &mut self.kind {
            change(options);
        }

        self
    }

    fn with_date_range_options(self, change: impl FnOnce(&mut DateOptions)) -> Self {
        self.with_date_options(|options| {
            if options.is_range {
                change(options);
            }
        })
    }

    fn default(&self) -> Option<String> {
        let Kind::Date(options) = &self.kind else {
            return self.default_value.clone();
        };

        if let Some(preset) = &options.default_preset {
            return Some(preset.clone());
        }

        if options.default_from.is_some() || options.default_to.is_some() {
            return Some(format!(
                "{}..{}",
                options.default_from.as_deref().unwrap_or_default(),
                options.default_to.as_deref().unwrap_or_default(),
            ));
        }

        self.default_value.clone()
    }

    pub(crate) fn validated_timezone(&self) -> Result<Option<TimeZone>> {
        let Kind::Date(options) = &self.kind else {
            return Ok(None);
        };

        if let Some(preset) = options
            .presets
            .iter()
            .find(|preset| !preset.has_valid_key())
        {
            return Err(Error::Definition(format!(
                "date range preset key [{}] of the [{}] filter must be non-empty and cannot contain '..'",
                preset.key, self.key,
            )));
        }

        if let Some(default_preset) = &options.default_preset
            && !options
                .presets
                .iter()
                .any(|preset| &preset.key == default_preset)
        {
            return Err(Error::Definition(format!(
                "the default preset [{default_preset}] is not one of the presets of the [{}] filter",
                self.key,
            )));
        }

        let Some(name) = options.timezone.as_deref() else {
            return Ok(None);
        };

        TimeZone::get(name).map(Some).map_err(|error| {
            Error::Definition(format!(
                "the timezone [{name}] of the [{}] filter is unknown: {error}",
                self.key,
            ))
        })
    }

    pub(crate) fn validate_multiple_options(&self) -> Result<()> {
        let Kind::Select(options, ..) = &self.kind else {
            return Ok(());
        };

        if !self.multiple {
            return self.validate_presets_need_multiple();
        }

        if let Some((value, _)) = options.iter().find(|(value, _)| value.contains(',')) {
            return Err(Error::Definition(format!(
                "the option [{value}] of the multiple [{}] filter contains a comma, which separates its values",
                self.key,
            )));
        }

        self.select_presets
            .iter()
            .try_for_each(|(label, values)| self.validate_preset(options, label, values))
    }

    fn validate_presets_need_multiple(&self) -> Result<()> {
        if self.select_presets.is_empty() {
            return Ok(());
        }

        Err(Error::Definition(format!(
            "the [{}] filter takes presets only when it is multiple",
            self.key,
        )))
    }

    fn validate_preset(
        &self,
        options: &[(String, String)],
        label: &str,
        values: &[String],
    ) -> Result<()> {
        if label.is_empty() {
            return Err(Error::Definition(format!(
                "a preset of the [{}] filter needs a label",
                self.key,
            )));
        }

        if values.is_empty() {
            return Err(Error::Definition(format!(
                "the preset [{label}] of the [{}] filter needs a list of option values",
                self.key,
            )));
        }

        let is_option =
            |value: &str| !value.is_empty() && options.iter().any(|(known, _)| known == value);
        let unknown = values.iter().find(|value| !is_option(value.as_str()));

        match unknown {
            Some(value) => Err(Error::Definition(format!(
                "the value [{value}] of the preset [{label}] is not an option of the [{}] filter",
                self.key,
            ))),
            None => Ok(()),
        }
    }

    pub(crate) fn selected_values(&self, value: &str) -> Vec<String> {
        let Kind::Select(options, ..) = &self.kind else {
            return Vec::new();
        };

        let mut selected: Vec<String> = Vec::new();

        for value in value
            .split(',')
            .map(|value| value.trim_matches(PHP_TRIMMED_CHARACTERS))
        {
            let is_known = options.iter().any(|(known, _)| known == value);

            if !value.is_empty() && is_known && !selected.iter().any(|chosen| chosen == value) {
                selected.push(value.to_owned());
            }
        }

        selected
    }

    pub(crate) fn matched_column(&self) -> Option<&str> {
        match &self.kind {
            Kind::Select(_, _, None) | Kind::Text => Some(&self.key),
            _ => None,
        }
    }

    pub(crate) fn value(&self, requested: Option<&Map<String, Value>>) -> Option<String> {
        match requested.and_then(|filters| filters.get(&self.key)) {
            Some(Value::String(value)) if value.is_empty() => None,
            Some(Value::String(value)) => Some(value.clone()),
            Some(Value::Array(_) | Value::Object(_)) | None => self.default(),
            Some(Value::Null) => None,
            Some(other) => Some(other.to_string()),
        }
    }

    fn options(&self) -> Vec<(String, String)> {
        let Kind::Select(options, ..) = &self.kind else {
            return Vec::new();
        };

        let mut all = Vec::with_capacity(options.len() + 1);

        if self.no_filter_option {
            all.push((String::new(), self.no_filter_option_label.clone()));
        }

        all.extend(
            options
                .iter()
                .filter(|(value, _)| !(self.no_filter_option && value.is_empty()))
                .cloned(),
        );

        all
    }

    pub(crate) fn props(&self, value: Option<&str>) -> Value {
        let mut props = self.base_props(value);

        if let Kind::Date(options) = &self.kind
            && !options.presets.is_empty()
            && let Value::Object(props) = &mut props
        {
            let presets: Vec<Value> = options
                .presets
                .iter()
                .map(|preset| json!({ "key": preset.key, "label": preset.display_label() }))
                .collect();

            props.insert("presets".to_owned(), Value::Array(presets));
        }

        if !self.select_presets.is_empty()
            && let Value::Object(props) = &mut props
        {
            let presets: Vec<Value> = self
                .select_presets
                .iter()
                .map(|(label, values)| json!({ "label": label, "values": values }))
                .collect();

            props.insert("presets".to_owned(), Value::Array(presets));
        }

        props
    }

    fn base_props(&self, value: Option<&str>) -> Value {
        let options = self.options();

        let option_map: Map<String, Value> = options
            .iter()
            .map(|(value, label)| (value.clone(), Value::from(label.as_str())))
            .collect();

        let option_list: Vec<Value> = options
            .iter()
            .map(|(value, label)| json!({ "value": value, "label": label }))
            .collect();

        json!({
            "key": self.key,
            "label": self.label,
            "options": php_object(option_map),
            "optionList": option_list,
            "value": value,
            "type": match &self.kind {
                Kind::Select(..) => "select",
                Kind::Text => "text",
                Kind::Date(options) if options.is_range => "date_range",
                Kind::Date(_) => "date",
            },
            "multiple": self.multiple,
        })
    }

    fn equals(column: Expr, value_type: ValueType, value: &str) -> Condition {
        let condition = match value_type {
            ValueType::Text => Some(column.eq(value)),
            ValueType::Integer => value
                .trim()
                .parse::<i64>()
                .ok()
                .map(|number| column.eq(number)),
            ValueType::Boolean => parse_boolean(value).map(|flag| column.eq(flag)),
        };

        condition.unwrap_or_else(|| db::any(Vec::<Condition>::new()))
    }

    fn is_in(column: Expr, value_type: ValueType, values: &[String]) -> Condition {
        let items: Vec<Expr> = values
            .iter()
            .filter_map(|value| match value_type {
                ValueType::Text => Some(value.as_str().into_expr()),
                ValueType::Integer => value.trim().parse::<i64>().ok().map(IntoExpr::into_expr),
                ValueType::Boolean => parse_boolean(value).map(IntoExpr::into_expr),
            })
            .collect();

        column.is_in(items)
    }

    pub(crate) fn apply(
        &self,
        query: Builder,
        value: &str,
        display_timezone: Option<&TimeZone>,
        scope: &ColumnScope,
    ) -> Builder {
        match &self.kind {
            Kind::Select(_, value_type, callback) if self.multiple => {
                self.apply_multiple(query, value, *value_type, callback.as_ref(), scope)
            }
            Kind::Select(_, value_type, None) => query.filter(
                scope.condition(&self.key, |column| Self::equals(column, *value_type, value)),
            ),
            Kind::Select(_, _, Some(callback)) => callback(query, value, &[]),
            Kind::Text => query.filter(scope.condition(&self.key, |column| column.contains(value))),
            Kind::Date(options) => self.apply_date(options, query, value, display_timezone, scope),
        }
    }

    fn apply_multiple(
        &self,
        query: Builder,
        value: &str,
        value_type: ValueType,
        callback: Option<&Callback>,
        scope: &ColumnScope,
    ) -> Builder {
        let values = self.selected_values(value);

        if values.is_empty() {
            return query;
        }

        if let Some(callback) = callback {
            return callback(query, value, &values);
        }

        query.filter(scope.condition(&self.key, |column| Self::is_in(column, value_type, &values)))
    }

    fn apply_date(
        &self,
        options: &DateOptions,
        mut query: Builder,
        value: &str,
        display_timezone: Option<&TimeZone>,
        scope: &ColumnScope,
    ) -> Builder {
        let column = &scope.qualified(options.column.as_deref().unwrap_or(&self.key));
        let end_column = options
            .end_column
            .as_deref()
            .map(|end_column| scope.qualified(end_column));
        let preset = options.presets.iter().find(|preset| preset.key == value);
        let (from, to) = date_range(options.is_range, value);

        if !options.date_only
            && display_timezone.is_none()
            && end_column.is_none()
            && preset.is_none()
        {
            if let Some(from) = from {
                query = query.filter(col(column).date().ge(from));
            }

            if let Some(to) = to {
                query = query.filter(col(column).date().le(to));
            }

            return query;
        }

        let compares_dates = display_timezone.is_none();
        let time_zone = display_timezone.cloned().unwrap_or(TimeZone::UTC);

        let (from, until) = match preset {
            Some(preset) => preset.range(
                &laravel::now().with_time_zone(time_zone),
                options.week_start,
            ),
            None => (
                from.and_then(|from| start_of_day(from, &time_zone)),
                to.and_then(|to| day_after(to, &time_zone)),
            ),
        };

        if options.date_only {
            return apply_date_only_bounds(query, column, end_column.as_deref(), from, until);
        }

        if let Some(until) = until {
            let condition = if compares_dates && is_start_of_day(&until) {
                col(column).date().lt(until.date())
            } else {
                col(column).lt(stored_moment(&until))
            };

            query = query.filter(condition);
        }

        let Some(from) = from else {
            return query;
        };

        if let Some(end_column) = &end_column {
            return query.filter(db::any([
                col(end_column).gt(stored_moment(&from)),
                col(end_column).is_null(),
            ]));
        }

        let condition = if compares_dates && is_start_of_day(&from) {
            col(column).date().ge(from.date())
        } else {
            col(column).ge(stored_moment(&from))
        };

        query.filter(condition)
    }
}

fn apply_date_only_bounds(
    mut query: Builder,
    column: &str,
    end_column: Option<&str>,
    from: Option<ZonedDateTime>,
    until: Option<ZonedDateTime>,
) -> Builder {
    if let Some(until) = until {
        query = query.filter(col(column).lt(until.date()));
    }

    let Some(from) = from else {
        return query;
    };

    match end_column {
        Some(end_column) => query.filter(db::any([
            col(end_column).ge(from.date()),
            col(end_column).is_null(),
        ])),
        None => query.filter(col(column).ge(from.date())),
    }
}

fn date_range(
    is_range: bool,
    value: &str,
) -> (
    Option<laravel::time::civil::Date>,
    Option<laravel::time::civil::Date>,
) {
    if !is_range {
        let date = valid_date(value);

        return (date, date);
    }

    match value.split_once("..") {
        Some((from, to)) => (valid_date(from), valid_date(to)),
        None => (valid_date(value), None),
    }
}

fn parse_boolean(value: &str) -> Option<bool> {
    match value.to_ascii_lowercase().as_str() {
        "1" | "true" => Some(true),
        "0" | "false" => Some(false),
        _ => None,
    }
}

pub(crate) fn php_object(map: Map<String, Value>) -> Value {
    let is_list = map
        .keys()
        .enumerate()
        .all(|(index, key)| key == &index.to_string());

    if is_list {
        return Value::Array(map.into_values().collect());
    }

    Value::Object(map)
}

fn collect<K: Into<OptionValue>, L: Into<String>>(
    options: impl IntoIterator<Item = (K, L)>,
) -> (Vec<(String, String)>, ValueType) {
    let options: Vec<(OptionValue, String)> = options
        .into_iter()
        .map(|(value, label)| (value.into(), label.into()))
        .collect();

    let value_types = || options.iter().map(|(value, _)| value.value_type);

    let value_type =
        if options.is_empty() || value_types().any(|value_type| value_type == ValueType::Text) {
            ValueType::Text
        } else if value_types().all(|value_type| value_type == ValueType::Boolean) {
            ValueType::Boolean
        } else {
            ValueType::Integer
        };

    let options = options
        .into_iter()
        .map(|(value, label)| (value.text, label))
        .collect();

    (options, value_type)
}

#[cfg(test)]
mod tests {
    use laravel::config::database::{ConnectionConfig, Database};
    use laravel::db::{DatabaseManager, Value as DatabaseValue};

    use super::{Filter, ValueType, parse_boolean, php_object};
    use crate::scope::ColumnScope;
    use crate::{DateRangePreset, Error};
    use serde_json::{Map, Value, json};

    fn value_type(filter: &Filter) -> ValueType {
        let super::Kind::Select(_, value_type, _) = &filter.kind else {
            panic!("not a select filter");
        };

        *value_type
    }

    #[test]
    fn it_infers_the_bound_type_from_the_option_keys() {
        assert_eq!(
            value_type(&Filter::select("category", [("office", "Office")])),
            ValueType::Text
        );
        assert_eq!(
            value_type(&Filter::select("active", [(1, "Yes"), (0, "No")])),
            ValueType::Integer
        );
        assert_eq!(
            value_type(&Filter::select("active", [(true, "Yes"), (false, "No")])),
            ValueType::Boolean
        );
    }

    #[test]
    fn it_binds_an_integer_filter_value_as_an_integer() {
        let connection = DatabaseManager::new(&Database::default(), std::env::temp_dir())
            .connect(ConnectionConfig::new("sqlite::memory:"))
            .unwrap();

        let filter = Filter::select("active", [(1, "Active"), (0, "Inactive")]);
        let sql = filter
            .apply(
                connection.table("products"),
                "0",
                None,
                &ColumnScope::default(),
            )
            .to_sql()
            .unwrap();

        assert_eq!(sql.bindings(), [DatabaseValue::BigInteger(Some(0))]);
    }

    #[test]
    fn it_matches_no_rows_for_a_value_of_the_wrong_type() {
        let connection = DatabaseManager::new(&Database::default(), std::env::temp_dir())
            .connect(ConnectionConfig::new("sqlite::memory:"))
            .unwrap();

        let filter = Filter::select("active", [(true, "Active"), (false, "Inactive")]);
        let sql = filter
            .apply(
                connection.table("products"),
                " 1",
                None,
                &ColumnScope::default(),
            )
            .to_sql()
            .unwrap();

        assert!(sql.bindings().is_empty());
    }

    #[test]
    fn it_binds_multiple_integer_values_as_integers() {
        let connection = DatabaseManager::new(&Database::default(), std::env::temp_dir())
            .connect(ConnectionConfig::new("sqlite::memory:"))
            .unwrap();

        let filter = Filter::select("active", [(1, "Active"), (0, "Inactive")]).multiple(true);
        let sql = filter
            .apply(
                connection.table("products"),
                "0,1,7",
                None,
                &ColumnScope::default(),
            )
            .to_sql()
            .unwrap();

        assert_eq!(
            sql.bindings(),
            [
                DatabaseValue::BigInteger(Some(0)),
                DatabaseValue::BigInteger(Some(1))
            ]
        );
    }

    #[test]
    fn it_refuses_an_option_with_a_comma_on_a_multiple_filter_only() {
        let options = [("open,closed", "Open or closed")];
        let invalid = [
            Filter::select("status", options).multiple(true),
            Filter::multiple_callback("status", options, |query, _, _| query),
        ];

        for filter in invalid {
            assert!(matches!(
                filter.validate_multiple_options(),
                Err(Error::Definition(message)) if message.contains("[open,closed]")
            ));
        }

        assert!(
            Filter::select("status", options)
                .validate_multiple_options()
                .is_ok()
        );
    }

    #[test]
    fn it_refuses_invalid_presets_of_a_select_filter() {
        let options = [("open", "Open"), ("closed", "Closed")];
        let invalid = [
            Filter::select("status", options).select_presets([("Open", ["open"])]),
            Filter::select("status", options)
                .multiple(true)
                .select_presets([("Open", ["open", "archived"])]),
            Filter::select("status", options)
                .multiple(true)
                .select_presets([("Open", Vec::<&str>::new())]),
            Filter::select("status", options)
                .multiple(true)
                .select_presets([("", ["open"])]),
        ];

        for filter in invalid {
            assert!(matches!(
                filter.validate_multiple_options(),
                Err(Error::Definition(_))
            ));
        }

        assert!(
            Filter::multiple_callback("status", options, |query, _, _| query)
                .select_presets([("Open", ["open"])])
                .validate_multiple_options()
                .is_ok()
        );
    }

    #[test]
    fn it_replaces_a_preset_with_the_same_label_in_place() {
        let filter = Filter::select("status", [("open", "Open"), ("closed", "Closed")])
            .multiple(true)
            .select_presets([("All", vec!["open", "closed"]), ("Open", vec!["open"])])
            .select_presets([("All", vec!["closed", "open", "closed"])]);

        assert_eq!(
            filter.props(None)["presets"],
            json!([
                { "label": "All", "values": ["closed", "open"] },
                { "label": "Open", "values": ["open"] },
            ])
        );
    }

    #[test]
    fn it_prefers_the_default_preset_over_a_default_range() {
        let filter = Filter::date_range("period")
            .default_from("2026-10-01")
            .presets([DateRangePreset::upcoming()])
            .default_preset("upcoming");

        assert_eq!(filter.value(None), Some("upcoming".to_owned()));
        assert_eq!(
            Filter::date_range("period")
                .default_to("2026-10-31")
                .value(None),
            Some("..2026-10-31".to_owned())
        );
        assert_eq!(
            Filter::date("day").default_from("2026-10-01").value(None),
            None
        );
    }

    #[test]
    fn it_refuses_invalid_date_filter_definitions() {
        let invalid = [
            Filter::date_range("period")
                .presets([DateRangePreset::upcoming()])
                .default_preset("past"),
            Filter::date_range("period")
                .presets([DateRangePreset::custom("a..b", |_| (None, None))]),
            Filter::date_range("period").presets([DateRangePreset::custom("", |_| (None, None))]),
            Filter::date("day").timezone("Mars/Olympus_Mons"),
        ];

        for filter in invalid {
            assert!(matches!(
                filter.validated_timezone(),
                Err(Error::Definition(_))
            ));
        }

        assert!(
            Filter::date("day")
                .timezone("Europe/Amsterdam")
                .validated_timezone()
                .unwrap()
                .is_some()
        );
    }

    #[test]
    fn it_reads_boolean_values_like_postgres_does() {
        assert_eq!(parse_boolean("1"), Some(true));
        assert_eq!(parse_boolean("FALSE"), Some(false));
        assert_eq!(parse_boolean("yes"), None);
    }

    #[test]
    fn it_encodes_sequential_integer_keys_as_a_list_like_php() {
        let mut map = Map::new();
        map.insert("0".to_owned(), json!("No"));
        map.insert("1".to_owned(), json!("Yes"));

        assert_eq!(php_object(map), json!(["No", "Yes"]));
        assert_eq!(php_object(Map::new()), Value::Array(Vec::new()));
    }
}

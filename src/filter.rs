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
use crate::number::NumberCondition;
use crate::scope::ColumnScope;
use crate::search::PHP_TRIMMED_CHARACTERS;
use crate::search_syntax::{
    DateCondition, Refusal, ResolvedToken, TokenScope, TokenValue, closest, is_valid_key, today,
};
use crate::{Error, Result};

type Callback = Arc<dyn Fn(Builder, &str, &[String]) -> Builder + Send + Sync>;
type Validator = Arc<dyn Fn(&str) -> std::result::Result<(), Option<String>> + Send + Sync>;
type TokenCallback = Arc<dyn Fn(Builder, &str, bool) -> Builder + Send + Sync>;

#[derive(Debug, Clone, PartialEq, Eq)]
enum SearchKey {
    Key,
    Named(String),
    Hidden,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ValueType {
    Text,
    Integer,
    Boolean,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OptionValue {
    pub(crate) text: String,
    pub(crate) value_type: ValueType,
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
    Number(Option<String>),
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
    pinned: bool,
    toggle: bool,
    search_key: SearchKey,
    validate_using: Option<Validator>,
    apply_using: Option<TokenCallback>,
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
            pinned: false,
            toggle: false,
            search_key: SearchKey::Key,
            validate_using: None,
            apply_using: None,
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

    pub fn number(key: impl Into<String>) -> Self {
        Self::new(key, Kind::Number(None), false)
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

    pub fn toggle<K, L>(
        key: impl Into<String>,
        options: impl IntoIterator<Item = (K, L)>,
        callback: impl Fn(Builder, &str) -> Builder + Send + Sync + 'static,
    ) -> Self
    where
        K: Into<OptionValue>,
        L: Into<String>,
    {
        let mut filter = Self::callback(key, options, callback);

        filter.no_filter_option = false;
        filter.toggle = true;

        filter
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
        if matches!(self.kind, Kind::Select(..)) && !self.toggle {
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
        if !matches!(self.kind, Kind::Select(..)) || self.toggle {
            return self;
        }

        for (label, values) in presets {
            let label = label.into();
            let values: Vec<String> = values.into_iter().map(|value| value.into().text).collect();

            match self
                .select_presets
                .iter_mut()
                .find(|(existing, _)| *existing == label)
            {
                Some(existing) => existing.1 = values,
                None => self.select_presets.push((label, values)),
            }
        }

        self
    }

    pub fn pinned(mut self, pinned: bool) -> Self {
        if !self.toggle {
            self.pinned = pinned;
        }

        self
    }

    pub fn search_key(mut self, key: impl Into<String>) -> Self {
        self.search_key = SearchKey::Named(key.into());
        self
    }

    pub fn without_search_key(mut self) -> Self {
        self.search_key = SearchKey::Hidden;
        self
    }

    pub fn validate_using(
        mut self,
        validate: impl Fn(&str) -> std::result::Result<(), Option<String>> + Send + Sync + 'static,
    ) -> Self {
        if self.takes_token_hooks() {
            self.validate_using = Some(Arc::new(validate));
        }

        self
    }

    pub fn apply_using(
        mut self,
        apply: impl Fn(Builder, &str, bool) -> Builder + Send + Sync + 'static,
    ) -> Self {
        if self.takes_token_hooks() {
            self.apply_using = Some(Arc::new(apply));
        }

        self
    }

    fn takes_token_hooks(&self) -> bool {
        matches!(self.kind, Kind::Select(_, _, Some(_))) && !self.toggle
    }

    pub fn column(mut self, column: impl Into<String>) -> Self {
        if let Kind::Number(number_column) = &mut self.kind {
            *number_column = Some(column.into());

            return self;
        }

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
        if self.toggle {
            return self
                .default_value
                .clone()
                .or_else(|| self.option_keys().next().map(str::to_owned));
        }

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

    fn option_keys(&self) -> impl Iterator<Item = &str> {
        let options: &[(String, String)] = match &self.kind {
            Kind::Select(options, ..) => options,
            _ => &[],
        };

        options.iter().map(|(value, _)| value.as_str())
    }

    pub(crate) fn validate_options(&self) -> Result<()> {
        self.validate_search_key()?;
        self.validate_toggle()?;
        self.validate_select_presets()?;

        if !self.multiple {
            return Ok(());
        }

        match self.option_keys().find(|value| value.contains(',')) {
            Some(value) => Err(Error::Definition(format!(
                "the option [{value}] of the multiple [{}] filter contains a comma, which separates its values",
                self.key,
            ))),
            None => Ok(()),
        }
    }

    fn validate_search_key(&self) -> Result<()> {
        let SearchKey::Named(key) = &self.search_key else {
            return Ok(());
        };

        if is_valid_key(key) {
            return Ok(());
        }

        Err(Error::Definition(format!(
            "the search key [{key}] of the [{}] filter may only hold letters, digits, underscores and dots, and must start with a letter or an underscore",
            self.key,
        )))
    }

    pub(crate) fn syntax_key(&self) -> Option<&str> {
        match &self.search_key {
            SearchKey::Key => Some(&self.key),
            SearchKey::Named(key) => Some(key),
            SearchKey::Hidden => None,
        }
    }

    pub(crate) fn label_text(&self) -> &str {
        &self.label
    }

    pub(crate) fn syntax_props(&self) -> Value {
        let (syntax_type, options): (&str, &[(String, String)]) = match &self.kind {
            Kind::Date(_) => ("date", &[]),
            Kind::Select(options, ..) if self.toggle => ("toggle", options),
            Kind::Select(options, ..) if options.is_empty() => ("text", options),
            Kind::Select(options, ..) => ("select", options),
            Kind::Text => ("text", &[]),
            Kind::Number(_) => ("number", &[]),
        };

        json!({
            "key": self.syntax_key(),
            "label": self.label,
            "type": syntax_type,
            "options": options
                .iter()
                .map(|(value, label)| json!({ "value": value, "label": label }))
                .collect::<Vec<_>>(),
        })
    }

    pub(crate) fn resolve_token_value(
        &self,
        value: &str,
        time_zone: Option<&TimeZone>,
    ) -> std::result::Result<TokenValue, Refusal> {
        let (options, callback) = match &self.kind {
            Kind::Number(_) => {
                return NumberCondition::parse(value)
                    .map(TokenValue::Number)
                    .ok_or(Refusal::InvalidNumber);
            }
            Kind::Date(_) => {
                return DateCondition::parse(value, today(time_zone))
                    .map(TokenValue::Date)
                    .ok_or(Refusal::InvalidDate);
            }
            Kind::Text => return Ok(TokenValue::Text(value.to_owned())),
            Kind::Select(options, _, callback) => (options, callback),
        };

        let needle = value.to_lowercase();

        if let Some((key, _)) = options
            .iter()
            .find(|(key, label)| key.to_lowercase() == needle || label.to_lowercase() == needle)
        {
            return Ok(TokenValue::Text(key.clone()));
        }

        if let Some(validate) = &self.validate_using {
            return match validate(value) {
                Ok(()) => Ok(TokenValue::Text(value.to_owned())),
                Err(Some(message)) if !message.is_empty() => Err(Refusal::Message(message)),
                Err(_) => Err(Refusal::InvalidValue),
            };
        }

        if options.is_empty() && callback.is_some() {
            return Ok(TokenValue::Text(value.to_owned()));
        }

        let candidates: Vec<&str> = options
            .iter()
            .flat_map(|(key, label)| [key.as_str(), label.as_str()])
            .collect();

        Err(Refusal::UnknownValue(closest(value, &candidates)))
    }

    pub(crate) fn apply_token(
        &self,
        query: Builder,
        token: &ResolvedToken,
        scope: &TokenScope,
    ) -> Builder {
        if let Kind::Select(_, _, Some(callback)) = &self.kind {
            return self.apply_callback_token(query, callback, token, scope);
        }

        let matches_any = db::any(
            token
                .values
                .iter()
                .map(|value| self.token_condition(value, scope)),
        );

        if !token.negated {
            return query.filter(matches_any);
        }

        match self.token_column(scope.columns) {
            Some(column) => query.filter(db::any([!matches_any, col(column).is_null()])),
            None => query.filter(!matches_any),
        }
    }

    fn apply_using_token(
        query: Builder,
        apply_using: &TokenCallback,
        values: &[String],
        negated: bool,
        scope: &TokenScope,
    ) -> Builder {
        if negated {
            return values
                .iter()
                .fold(query, |query, value| apply_using(query, value, true));
        }

        if let [value] = values {
            return apply_using(query, value, false);
        }

        let matching: Vec<Condition> = values
            .iter()
            .filter_map(|value| scope.matching_rows(|rows| apply_using(rows, value, false)))
            .collect();

        if matching.is_empty() {
            return query;
        }

        query.filter(db::any(matching))
    }

    fn apply_callback_token(
        &self,
        query: Builder,
        callback: &Callback,
        token: &ResolvedToken,
        scope: &TokenScope,
    ) -> Builder {
        let values = token.text_values();

        if let Some(apply_using) = &self.apply_using {
            return Self::apply_using_token(query, apply_using, &values, token.negated, scope);
        }

        if self.multiple {
            let joined = values.join(",");

            if !token.negated {
                return callback(query, &joined, &values);
            }

            return query.filter(
                scope
                    .matching_rows(|rows| callback(rows, &joined, &values))
                    .map(|matching| !matching),
            );
        }

        if let (false, [value]) = (token.negated, values.as_slice()) {
            return callback(query, value, &[]);
        }

        let matching: Vec<Condition> = values
            .iter()
            .filter_map(|value| scope.matching_rows(|rows| callback(rows, value, &[])))
            .collect();

        if matching.is_empty() {
            return query;
        }

        let matches_any = db::any(matching);

        if token.negated {
            return query.filter(!matches_any);
        }

        query.filter(matches_any)
    }

    fn token_condition(&self, value: &TokenValue, scope: &TokenScope) -> Condition {
        match (&self.kind, value) {
            (Kind::Number(column), TokenValue::Number(condition)) => condition
                .condition(
                    &scope
                        .columns
                        .qualified(column.as_deref().unwrap_or(&self.key)),
                )
                .unwrap_or_else(|| db::any(Vec::<Condition>::new())),
            (Kind::Date(options), TokenValue::Date(condition)) => {
                let range = DateOptions {
                    is_range: true,
                    presets: Vec::new(),
                    ..options.clone()
                };

                db::all(self.date_conditions(
                    &range,
                    &condition.filter_value(),
                    scope.display_timezone,
                    scope.columns,
                ))
            }
            (Kind::Text, TokenValue::Text(text)) => scope
                .columns
                .condition(&self.key, |column| column.contains(text)),
            (Kind::Select(_, value_type, _), TokenValue::Text(text)) => scope
                .columns
                .condition(&self.key, |column| Self::equals(column, *value_type, text)),
            _ => db::any(Vec::<Condition>::new()),
        }
    }

    fn token_column(&self, columns: &ColumnScope) -> Option<String> {
        match &self.kind {
            Kind::Number(column) => Some(columns.qualified(column.as_deref().unwrap_or(&self.key))),
            Kind::Date(options) => {
                Some(columns.qualified(options.column.as_deref().unwrap_or(&self.key)))
            }
            _ if columns.is_related(&self.key) => None,
            _ => Some(columns.qualified(&self.key)),
        }
    }

    fn validate_toggle(&self) -> Result<()> {
        if !self.toggle {
            return Ok(());
        }

        let mut distinct_keys: Vec<&str> = self.option_keys().collect();
        distinct_keys.sort_unstable();
        distinct_keys.dedup();

        if distinct_keys.len() < 2 {
            return Err(Error::Definition(format!(
                "the toggle filter [{}] needs at least two options",
                self.key,
            )));
        }

        match &self.default_value {
            Some(default) if !self.option_keys().any(|value| value == default) => {
                Err(Error::Definition(format!(
                    "the default value [{default}] is not one of the options of the [{}] toggle filter",
                    self.key,
                )))
            }
            _ => Ok(()),
        }
    }

    fn validate_select_presets(&self) -> Result<()> {
        if self.select_presets.is_empty() {
            return Ok(());
        }

        if !self.multiple {
            return Err(Error::Definition(format!(
                "the [{}] filter takes presets only with multiple(true)",
                self.key,
            )));
        }

        for (label, values) in &self.select_presets {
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

            if let Some(value) = values
                .iter()
                .find(|value| value.is_empty() || !self.option_keys().any(|known| known == *value))
            {
                return Err(Error::Definition(format!(
                    "the value [{value}] of the preset [{label}] is not an option of the [{}] filter",
                    self.key,
                )));
            }
        }

        Ok(())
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
        if self.toggle {
            return self.toggle_value(requested);
        }

        match requested.and_then(|filters| filters.get(&self.key)) {
            Some(Value::String(value)) if value.is_empty() => None,
            Some(Value::String(value)) => Some(value.clone()),
            Some(Value::Array(_) | Value::Object(_)) | None => self.default(),
            Some(Value::Null) => None,
            Some(other) => Some(other.to_string()),
        }
    }

    fn toggle_value(&self, requested: Option<&Map<String, Value>>) -> Option<String> {
        let requested = match requested.and_then(|filters| filters.get(&self.key)) {
            Some(Value::String(value)) => Some(value.clone()),
            Some(Value::Number(number)) => Some(number.to_string()),
            _ => None,
        };

        requested
            .filter(|value| self.option_keys().any(|known| known == value))
            .or_else(|| self.default())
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

        let Value::Object(object) = &mut props else {
            return props;
        };

        let presets = self.preset_props();

        if !presets.is_empty() {
            object.insert("presets".to_owned(), Value::Array(presets));
        }

        if self.pinned {
            object.insert("pinned".to_owned(), Value::Bool(true));
        }

        if self.toggle {
            object.insert("toggle".to_owned(), Value::Bool(true));
            object.insert(
                "defaultValue".to_owned(),
                self.default().map_or(Value::Null, Value::String),
            );
        }

        props
    }

    fn preset_props(&self) -> Vec<Value> {
        if let Kind::Date(options) = &self.kind {
            return options
                .presets
                .iter()
                .map(|preset| json!({ "key": preset.key, "label": preset.display_label() }))
                .collect();
        }

        self.select_presets
            .iter()
            .map(|(label, values)| {
                let mut unique: Vec<&String> = Vec::new();

                for value in values {
                    if !unique.contains(&value) {
                        unique.push(value);
                    }
                }

                json!({ "label": label, "values": unique })
            })
            .collect()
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
                Kind::Number(_) => "number",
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
            Kind::Number(column) => {
                let column = scope.qualified(column.as_deref().unwrap_or(&self.key));

                query.filter(NumberCondition::range(value).condition(&column))
            }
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
        query: Builder,
        value: &str,
        display_timezone: Option<&TimeZone>,
        scope: &ColumnScope,
    ) -> Builder {
        self.date_conditions(options, value, display_timezone, scope)
            .into_iter()
            .fold(query, Builder::filter)
    }

    fn date_conditions(
        &self,
        options: &DateOptions,
        value: &str,
        display_timezone: Option<&TimeZone>,
        scope: &ColumnScope,
    ) -> Vec<Condition> {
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
            return [
                from.map(|from| col(column).date().ge(from)),
                to.map(|to| col(column).date().le(to)),
            ]
            .into_iter()
            .flatten()
            .collect();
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
            return date_only_bounds(column, end_column.as_deref(), from, until);
        }

        let mut conditions = Vec::new();

        if let Some(until) = until {
            conditions.push(if compares_dates && is_start_of_day(&until) {
                col(column).date().lt(until.date())
            } else {
                col(column).lt(stored_moment(&until))
            });
        }

        let Some(from) = from else {
            return conditions;
        };

        conditions.push(match &end_column {
            Some(end_column) => db::any([
                col(end_column).gt(stored_moment(&from)),
                col(end_column).is_null(),
            ]),
            None if compares_dates && is_start_of_day(&from) => col(column).date().ge(from.date()),
            None => col(column).ge(stored_moment(&from)),
        });

        conditions
    }
}

fn date_only_bounds(
    column: &str,
    end_column: Option<&str>,
    from: Option<ZonedDateTime>,
    until: Option<ZonedDateTime>,
) -> Vec<Condition> {
    let until = until.map(|until| col(column).lt(until.date()));

    let from = from.map(|from| match end_column {
        Some(end_column) => db::any([col(end_column).ge(from.date()), col(end_column).is_null()]),
        None => col(column).ge(from.date()),
    });

    [until, from].into_iter().flatten().collect()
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
                filter.validate_options(),
                Err(Error::Definition(message)) if message.contains("[open,closed]")
            ));
        }

        assert!(Filter::select("status", options).validate_options().is_ok());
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

    fn scope_toggle() -> Filter {
        Filter::toggle(
            "scope",
            [
                ("all", "All bookings"),
                ("without_subscription", "Without subscription"),
            ],
            |query, _| query,
        )
        .label("Scope")
    }

    fn requested(value: Value) -> Map<String, Value> {
        let mut filters = Map::new();
        filters.insert("scope".to_owned(), value);
        filters
    }

    #[test]
    fn it_sends_a_toggle_filter_as_a_select_without_a_no_filter_option() {
        let filter = scope_toggle();

        assert_eq!(
            serde_json::to_string(&filter.props(filter.value(None).as_deref())).unwrap(),
            serde_json::to_string(&json!({
                "key": "scope",
                "label": "Scope",
                "options": { "all": "All bookings", "without_subscription": "Without subscription" },
                "optionList": [
                    { "value": "all", "label": "All bookings" },
                    { "value": "without_subscription", "label": "Without subscription" },
                ],
                "value": "all",
                "type": "select",
                "multiple": false,
                "toggle": true,
                "defaultValue": "all",
            }))
            .unwrap()
        );
        assert!(
            Filter::callback("status", [("open", "Open")], |query, _| query)
                .props(None)
                .get("toggle")
                .is_none()
        );
    }

    #[test]
    fn it_sends_the_default_value_of_a_toggle_filter_as_a_string() {
        let years = Filter::toggle("year", [(2025, "2025"), (2026, "2026")], |query, _| query)
            .default_value("2026");

        assert_eq!(years.props(Some("2025"))["defaultValue"], json!("2026"));
        assert!(
            Filter::select("status", [("open", "Open")])
                .default_value("open")
                .props(None)
                .get("defaultValue")
                .is_none()
        );
    }

    #[test]
    fn it_falls_back_to_the_default_value_of_a_toggle_filter() {
        let filter = scope_toggle().default_value("without_subscription");

        assert_eq!(filter.value(None), Some("without_subscription".to_owned()));
        assert_eq!(
            filter.value(Some(&requested(json!("all")))),
            Some("all".to_owned())
        );

        for unknown in [json!("archived"), json!(""), json!(null), json!(["all"])] {
            assert_eq!(
                filter.value(Some(&requested(unknown))),
                Some("without_subscription".to_owned())
            );
        }

        let years = Filter::toggle("scope", [(2025, "2025"), (2026, "2026")], |query, _| query);

        assert_eq!(
            years.value(Some(&requested(json!(2026)))),
            Some("2026".to_owned())
        );
        assert_eq!(
            years.value(Some(&requested(json!("02026")))),
            Some("2025".to_owned())
        );
    }

    #[test]
    fn it_refuses_an_invalid_toggle_filter() {
        let invalid = [
            Filter::toggle("scope", [("all", "All")], |query, _| query),
            Filter::toggle(
                "scope",
                [("all", "All"), ("all", "Everything")],
                |query, _| query,
            ),
            Filter::toggle("scope", Vec::<(&str, &str)>::new(), |query, _| query),
            scope_toggle().default_value("archived"),
        ];

        for filter in invalid {
            assert!(matches!(
                filter.validate_options(),
                Err(Error::Definition(_))
            ));
        }

        assert!(scope_toggle().validate_options().is_ok());
    }

    #[test]
    fn it_takes_no_multiple_presets_or_pin_on_a_toggle_filter() {
        let props = scope_toggle()
            .multiple(true)
            .select_presets([("All", ["all"])])
            .pinned(true)
            .props(None);

        assert_eq!(props["multiple"], json!(false));
        assert!(props.get("presets").is_none());
        assert!(props.get("pinned").is_none());
    }

    #[test]
    fn it_sends_the_presets_of_a_multiple_filter_as_option_values() {
        let filter = Filter::select("status", [(1, "Open"), (2, "Waiting"), (7, "Review")])
            .multiple(true)
            .select_presets([("Action needed", vec![7, 1, 7]), ("All open", vec![1, 2])])
            .pinned(true);

        assert!(filter.validate_options().is_ok());
        assert_eq!(
            serde_json::to_string(&filter.props(None)["presets"]).unwrap(),
            serde_json::to_string(&json!([
                { "label": "Action needed", "values": ["7", "1"] },
                { "label": "All open", "values": ["1", "2"] },
            ]))
            .unwrap()
        );
        assert_eq!(filter.props(None)["pinned"], json!(true));
        assert!(
            Filter::select("status", [("open", "Open")])
                .props(None)
                .get("pinned")
                .is_none()
        );
    }

    #[test]
    fn it_refuses_an_invalid_preset_on_a_select_filter() {
        let options = [("open", "Open"), ("closed", "Closed")];
        let invalid = [
            Filter::select("status", options).select_presets([("Open", vec!["open"])]),
            Filter::select("status", options)
                .multiple(true)
                .select_presets([("Open", vec!["open", "archived"])]),
            Filter::select("status", options)
                .multiple(true)
                .select_presets([("Open", Vec::<&str>::new())]),
            Filter::select("status", options)
                .multiple(true)
                .select_presets([("", vec!["open"])]),
        ];

        for filter in invalid {
            assert!(matches!(
                filter.validate_options(),
                Err(Error::Definition(_))
            ));
        }
    }
}

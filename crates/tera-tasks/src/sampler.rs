//! The sampler of the parameter sets (Dokumentasi.md section 8.3).
//!
//! The values of a set are drawn from the domains of the task, in the order the task spec writes
//! them. Every domain consumes one draw, except the window of two dates, which consumes two: the
//! first day of the window, then its span.

use std::collections::BTreeMap;

use tera_core::types::{DomainKind, TaskSpec};

use crate::dates::{format_date, parse_date};
use crate::prng::{SeedTag, SplitMix64, below, seed32};

/// The most draws a redraw makes before it keeps the last one (section 8.3).
pub const MAX_REDRAWS: u32 = 64;

/// The most values a domain may hold; the generator of the reference draws no more.
const MAX_VALUES: i64 = 1 << 32;

/// The error of a domain of a task spec.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DomainError {
    /// The domain is missing a value.
    Missing {
        /// The domain that misses the value.
        domain: String,
        /// The value that is missing.
        key: String,
    },
    /// The domain holds a value of the wrong kind.
    WrongType {
        /// The domain that holds the value.
        domain: String,
        /// The value of the wrong kind.
        key: String,
    },
    /// The domain holds a value outside its range.
    OutOfRange {
        /// The domain that holds the value.
        domain: String,
        /// The value outside the range.
        key: String,
    },
    /// The domain is empty.
    Empty {
        /// The domain that is empty.
        domain: String,
    },
}

/// The values a parameter of a task may take.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParamValue {
    /// An integer.
    Integer(i64),
    /// A text.
    Text(String),
    /// A date, as `YYYY-MM-DD`.
    Date(String),
    /// The two days of a window: the first day and the day the window ends.
    DateWindow {
        /// The first day of the window.
        start: String,
        /// The day the window ends.
        end: String,
    },
}

impl ParamValue {
    /// The value as the text of a literal.
    #[must_use]
    pub fn to_text(&self) -> String {
        match self {
            Self::Integer(value) => value.to_string(),
            Self::Text(value) | Self::Date(value) => value.clone(),
            Self::DateWindow { start, end } => format!("{start}/{end}"),
        }
    }
}

/// One set of values of the parameters of a task (section 8.3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParamSet {
    /// The index of the set in the sequence of its tag.
    pub set_index: u32,
    /// The value of every domain of the task, by the name of the domain.
    pub values: BTreeMap<String, ParamValue>,
}

impl ParamSet {
    /// The value of one domain.
    #[must_use]
    pub fn value(&self, name: &str) -> Option<&ParamValue> {
        self.values.get(name)
    }

    /// The values of the parameters of the task, in the order of the signature: the first value
    /// belongs to `$1`, the second to `$2`, and so on.
    ///
    /// A window of two dates fills two parameters: the first day of the window, then the day it
    /// ends.
    #[must_use]
    pub fn ordered(&self, spec: &TaskSpec) -> Vec<ParamValue> {
        let mut ordered = Vec::new();
        for domain in &spec.param_domains {
            let Some(value) = self.values.get(&domain.name) else {
                continue;
            };
            match value {
                ParamValue::DateWindow { start, end } => {
                    ordered.push(ParamValue::Date(start.clone()));
                    ordered.push(ParamValue::Date(end.clone()));
                }
                other => ordered.push(other.clone()),
            }
        }
        ordered
    }
}

/// The values one domain of a task may take, read from the table of the domain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DomainSpec {
    /// One value out of a list.
    Choice {
        /// The values of the list.
        values: Vec<ParamValue>,
    },
    /// An integer in a range.
    IntRange {
        /// The first value of the range.
        min: i64,
        /// The last value of the range.
        max: i64,
        /// The distance between two values.
        step: i64,
    },
    /// A date in a range.
    DateRange {
        /// The first day of the range.
        start: String,
        /// The last day of the range.
        end: String,
    },
    /// A window of dates.
    DateWindow {
        /// The first day of the window may be.
        start_min: String,
        /// The last day the window may start on.
        start_max: String,
        /// The least span of the window.
        span_min: i64,
        /// The largest span of the window.
        span_max: i64,
    },
    /// A text built from a template.
    TextTemplate {
        /// The text, with a `{0}`, `{1}`, and so on per slot.
        template: String,
        /// The values of every slot.
        slots: Vec<Vec<String>>,
    },
}

impl std::fmt::Display for DomainError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Missing { domain, key } => {
                write!(formatter, "the domain {domain} misses the value {key}")
            }
            Self::WrongType { domain, key } => {
                write!(
                    formatter,
                    "the domain {domain} holds a wrong value for {key}"
                )
            }
            Self::OutOfRange { domain, key } => {
                write!(formatter, "the domain {domain} holds a value outside {key}")
            }
            Self::Empty { domain } => write!(formatter, "the domain {domain} is empty"),
        }
    }
}

impl std::error::Error for DomainError {}

impl DomainSpec {
    /// The values of the domain, read from the table of the task spec.
    ///
    /// # Errors
    ///
    /// Returns [`DomainError`] when the table misses a value, holds a value of the wrong kind, or
    /// holds a value outside its range.
    pub fn read(domain: &str, kind: DomainKind, table: &toml::Table) -> Result<Self, DomainError> {
        match kind {
            DomainKind::Choice => Self::read_choice(domain, table),
            DomainKind::IntRange => Self::read_int_range(domain, table),
            DomainKind::DateRange => Self::read_date_range(domain, table),
            DomainKind::DateWindow => Self::read_date_window(domain, table),
            DomainKind::TextTemplate => Self::read_text_template(domain, table),
        }
    }

    /// The values of a choice.
    fn read_choice(domain: &str, table: &toml::Table) -> Result<Self, DomainError> {
        let values = table.get("values").ok_or_else(|| DomainError::Missing {
            domain: domain.to_string(),
            key: "values".to_string(),
        })?;
        let list = values.as_array().ok_or_else(|| DomainError::WrongType {
            domain: domain.to_string(),
            key: "values".to_string(),
        })?;
        if list.is_empty() {
            return Err(DomainError::Empty {
                domain: domain.to_string(),
            });
        }
        let mut values = Vec::with_capacity(list.len());
        for value in list {
            values.push(read_value(domain, "values", value)?);
        }
        Ok(Self::Choice { values })
    }

    /// The values of a range of integers.
    fn read_int_range(domain: &str, table: &toml::Table) -> Result<Self, DomainError> {
        let min = read_integer(domain, table, "min")?;
        let max = read_integer(domain, table, "max")?;
        let step = match table.get("step") {
            Some(value) => value.as_integer().ok_or_else(|| DomainError::WrongType {
                domain: domain.to_string(),
                key: "step".to_string(),
            })?,
            None => 1,
        };
        let span = max.checked_sub(min);
        let Some(span) = span else {
            return Err(DomainError::OutOfRange {
                domain: domain.to_string(),
                key: "min".to_string(),
            });
        };
        if step < 1 || max < min || span % step != 0 {
            return Err(DomainError::OutOfRange {
                domain: domain.to_string(),
                key: "min".to_string(),
            });
        }
        if span / step + 1 > MAX_VALUES {
            return Err(DomainError::OutOfRange {
                domain: domain.to_string(),
                key: "max".to_string(),
            });
        }
        Ok(Self::IntRange { min, max, step })
    }

    /// The values of a range of dates.
    fn read_date_range(domain: &str, table: &toml::Table) -> Result<Self, DomainError> {
        let start = read_text(domain, table, "start")?;
        let end = read_text(domain, table, "end")?;
        let first = parse_date(&start);
        let last = parse_date(&end);
        let (Ok(first), Ok(last)) = (first, last) else {
            return Err(DomainError::OutOfRange {
                domain: domain.to_string(),
                key: "start".to_string(),
            });
        };
        if last < first {
            return Err(DomainError::OutOfRange {
                domain: domain.to_string(),
                key: "end".to_string(),
            });
        }
        Ok(Self::DateRange { start, end })
    }

    /// The values of a window of dates.
    fn read_date_window(domain: &str, table: &toml::Table) -> Result<Self, DomainError> {
        let start_min = read_text(domain, table, "start_min")?;
        let start_max = read_text(domain, table, "start_max")?;
        let span_min = read_integer(domain, table, "span_min")?;
        let span_max = read_integer(domain, table, "span_max")?;
        let first = parse_date(&start_min);
        let last = parse_date(&start_max);
        let (Ok(first), Ok(last)) = (first, last) else {
            return Err(DomainError::OutOfRange {
                domain: domain.to_string(),
                key: "start_min".to_string(),
            });
        };
        if last < first || span_min < 0 || span_max < span_min {
            return Err(DomainError::OutOfRange {
                domain: domain.to_string(),
                key: "start_min".to_string(),
            });
        }
        Ok(Self::DateWindow {
            start_min,
            start_max,
            span_min,
            span_max,
        })
    }

    /// The values of a text built from a template.
    fn read_text_template(domain: &str, table: &toml::Table) -> Result<Self, DomainError> {
        let template = read_text(domain, table, "template")?;
        let slots = table.get("slots").ok_or_else(|| DomainError::Missing {
            domain: domain.to_string(),
            key: "slots".to_string(),
        })?;
        let list = slots.as_array().ok_or_else(|| DomainError::WrongType {
            domain: domain.to_string(),
            key: "slots".to_string(),
        })?;
        let mut values = Vec::with_capacity(list.len());
        for slot in list {
            let words = slot.as_array().ok_or_else(|| DomainError::WrongType {
                domain: domain.to_string(),
                key: "slots".to_string(),
            })?;
            if words.is_empty() {
                return Err(DomainError::Empty {
                    domain: domain.to_string(),
                });
            }
            let mut slot_values = Vec::with_capacity(words.len());
            for word in words {
                slot_values.push(
                    word.as_str()
                        .ok_or_else(|| DomainError::WrongType {
                            domain: domain.to_string(),
                            key: "slots".to_string(),
                        })?
                        .to_string(),
                );
            }
            values.push(slot_values);
        }
        Ok(Self::TextTemplate {
            template,
            slots: values,
        })
    }
}

fn read_value(domain: &str, key: &str, value: &toml::Value) -> Result<ParamValue, DomainError> {
    if let Some(number) = value.as_integer() {
        return Ok(ParamValue::Integer(number));
    }
    if let Some(text) = value.as_str() {
        return Ok(ParamValue::Text(text.to_string()));
    }
    Err(DomainError::WrongType {
        domain: domain.to_string(),
        key: key.to_string(),
    })
}

fn read_integer(domain: &str, table: &toml::Table, key: &str) -> Result<i64, DomainError> {
    let value = table.get(key).ok_or_else(|| DomainError::Missing {
        domain: domain.to_string(),
        key: key.to_string(),
    })?;
    value.as_integer().ok_or_else(|| DomainError::WrongType {
        domain: domain.to_string(),
        key: key.to_string(),
    })
}

fn read_text(domain: &str, table: &toml::Table, key: &str) -> Result<String, DomainError> {
    let value = table.get(key).ok_or_else(|| DomainError::Missing {
        domain: domain.to_string(),
        key: key.to_string(),
    })?;
    value
        .as_str()
        .map(ToString::to_string)
        .ok_or_else(|| DomainError::WrongType {
            domain: domain.to_string(),
            key: key.to_string(),
        })
}

/// The generator of one set of parameters.
#[derive(Debug, Clone)]
struct Sampler {
    draws: SplitMix64,
}

impl Sampler {
    /// The generator of the set of the task.
    fn new(tag: SeedTag, seed32raw: &[u8; 32], task_id: &str, set_index: u32) -> Self {
        Self {
            draws: SplitMix64::from_seed32(&seed32(tag, seed32raw, task_id, set_index)),
        }
    }

    /// The value of one domain.
    fn draw(&mut self, domain: &DomainSpec) -> ParamValue {
        match domain {
            DomainSpec::Choice { values } => {
                let index = self.draw_index(values.len());
                values[index].clone()
            }
            DomainSpec::IntRange { min, max, step } => {
                let count = (max - min) / step + 1;
                let index = self.draw_below(count);
                ParamValue::Integer(min + step * index)
            }
            DomainSpec::DateRange { start, end } => {
                let first = parse_date(start).unwrap_or_default();
                let last = parse_date(end).unwrap_or_default();
                let days = last - first;
                let offset = self.draw_below((days + 1).max(1));
                let day = format_date(first + offset).unwrap_or_default();
                ParamValue::Date(day)
            }
            DomainSpec::DateWindow {
                start_min,
                start_max,
                span_min,
                span_max,
            } => {
                let first = parse_date(start_min).unwrap_or_default();
                let last = parse_date(start_max).unwrap_or_default();
                let days = (last - first).max(0);
                let offset = self.draw_below(days + 1);
                let start = first + offset;
                let span = span_min + self.draw_below(span_max - span_min + 1);
                let end = start + span;
                ParamValue::DateWindow {
                    start: format_date(start).unwrap_or_default(),
                    end: format_date(end).unwrap_or_default(),
                }
            }
            DomainSpec::TextTemplate { template, slots } => {
                let mut text = template.clone();
                for (index, values) in slots.iter().enumerate() {
                    let value = &values[self.draw_index(values.len())];
                    text = text.replace(&format!("{{{index}}}"), value);
                }
                ParamValue::Text(text)
            }
        }
    }

    /// The index of one of `count` values.
    fn draw_index(&mut self, count: usize) -> usize {
        let bound = u64::try_from(count).expect("the length of a domain fits in a u64");
        let index = below(&mut self.draws, bound);
        usize::try_from(index).expect("the index of a domain fits in a usize")
    }

    /// A number below `count`.
    fn draw_below(&mut self, count: i64) -> i64 {
        let bound = u64::try_from(count).expect("the count of a domain fits in a u64");
        let index = below(&mut self.draws, bound);
        i64::try_from(index).expect("the index of a domain fits in an i64")
    }
}

/// The set of the parameters of the task at the index of the sequence of its tag (section 8.3).
///
/// The set is drawn from the seed of the tag: the public sets come from the public seed, the
/// hidden and the verify sets from the result seed.
///
/// # Panics
///
/// Panics when a domain of the task is malformed; `load_spec` refuses such a spec before it
/// reaches the sampler.
#[must_use]
pub fn sample_sets(
    spec: &TaskSpec,
    tag: SeedTag,
    seed32raw: &[u8; 32],
    set_index: u32,
) -> ParamSet {
    let mut sampler = Sampler::new(tag, seed32raw, &spec.task_id, set_index);
    let mut values = BTreeMap::new();
    for domain in &spec.param_domains {
        let parsed = DomainSpec::read(&domain.name, domain.kind, &domain.spec)
            .unwrap_or_else(|error| panic!("the domain {} of the task: {error}", domain.name));
        values.insert(domain.name.clone(), sampler.draw(&parsed));
    }
    ParamSet { set_index, values }
}

/// The set of the parameters whose anchor result holds at least `min_result_rows` rows
/// (section 8.3).
///
/// A draw whose anchor result holds fewer rows than the task asks for is replaced by the next
/// draw of the same sequence. The last draw is kept when no draw of the sequence qualifies.
#[must_use]
pub fn sample_set_with_anchor<F>(
    spec: &TaskSpec,
    tag: SeedTag,
    seed32raw: &[u8; 32],
    set_index: u32,
    anchor_rows: F,
) -> ParamSet
where
    F: Fn(&ParamSet) -> u64,
{
    let mut set = sample_sets(spec, tag, seed32raw, set_index);
    let mut redraws = 0_u32;
    while anchor_rows(&set) < u64::from(spec.min_result_rows) && redraws < MAX_REDRAWS {
        redraws += 1;
        set = sample_sets(spec, tag, seed32raw, set_index.saturating_add(redraws));
    }
    set
}

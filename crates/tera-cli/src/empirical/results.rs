//! The shape of the file of the results (Dokumentasi.md section 5.7, section 13.3).
//!
//! The file `benchmarks/results.json` is the artefact that travels: the portal reads it,
//! and the schema of `docs/reference/results.schema.json` describes it. The types of this
//! module are the types of that schema, so that the file the harness writes and the
//! schema the portal holds cannot drift apart.

use serde::{Deserialize, Serialize};

/// The version of the shape of the file.
pub const SCHEMA_VERSION: &str = "1";

/// The rule of the decision of section 13.3, as the file names it.
pub const DECISION_RULE: &str = "arms 2 and 3 are approximately equal when their median \
reductions differ by less than 5 percentage points and the 95 percent bootstrap confidence \
intervals overlap";

/// The architecture of the runner that measured the run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Arch {
    /// The runner is a machine of the `x86_64` family.
    X86_64,
    /// The runner is a machine of the arm64 family.
    Arm64,
}

impl Arch {
    /// The name of the architecture, as the file and the schema carry it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::X86_64 => "x86_64",
            Self::Arm64 => "arm64",
        }
    }

    /// The architecture of the machine the harness runs on.
    ///
    /// The names of Rust and the names of the schema are not the same: `aarch64` is
    /// `arm64` in the file.
    ///
    /// # Errors
    ///
    /// Returns `None` when the architecture of the machine is not one of the two the schema
    /// holds.
    pub fn of_host() -> Option<Self> {
        match std::env::consts::ARCH {
            "x86_64" => Some(Self::X86_64),
            "aarch64" => Some(Self::Arm64),
            _ => None,
        }
    }
}

/// The three arms of the comparison (section 13.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArmName {
    /// One call of the model.
    OneShotLlm,
    /// One agent that runs the loop of section 6.8.
    AgentLoop,
    /// Several miners that run the loop of section 6.8, and the best of them.
    MinersBestOfN,
}

impl ArmName {
    /// The name of the arm, as the file and the schema carry it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::OneShotLlm => "one_shot_llm",
            Self::AgentLoop => "agent_loop",
            Self::MinersBestOfN => "miners_best_of_n",
        }
    }

    /// Every arm of the comparison, in the order of the run.
    #[must_use]
    pub const fn all() -> [Self; 3] {
        [Self::OneShotLlm, Self::AgentLoop, Self::MinersBestOfN]
    }
}

/// The anchor of a task, as the plan of the sandbox measured it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AnchorRecord {
    /// The blocks the anchor read.
    pub buffers: u64,
    /// The cost the planner estimated for the anchor.
    pub cost: f64,
    /// The statement of the anchor.
    pub sql: String,
}

/// The best answer of a task, over every arm.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BestRecord {
    /// The statement of the answer.
    pub sql: String,
    /// The statements of the indexes of the answer.
    pub indexes: Vec<String>,
    /// The blocks the answer read.
    pub buffers: u64,
    /// The cost the planner estimated for the answer.
    pub cost: f64,
    /// On how many sets and on how many instances the equivalence was checked.
    pub equivalent_on: EquivalentOn,
}

/// The sets and the instances the equivalence was checked on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EquivalentOn {
    /// The number of the parameter sets of the check.
    pub param_sets: u32,
    /// The number of the pairs of a set and a database of the check.
    pub instances: u32,
}

/// One arm of one task.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ArmRecord {
    /// The arm of the comparison.
    pub arm: ArmName,
    /// The number of the answers the arm produced for the task.
    pub n: u32,
    /// The model every answer of the arm came from.
    pub model: String,
    /// The share of the answers that were equivalent, in percent.
    pub pct_equivalent: f64,
    /// The median reduction of the Buffer I/O, in percent.
    pub median_reduction: f64,
    /// The p90 reduction of the Buffer I/O, in percent.
    pub p90_reduction: f64,
    /// The 95 percent bootstrap confidence interval of the median reduction.
    pub median_reduction_ci: [f64; 2],
    /// What the arm cost, in US dollars.
    pub cost_usd: f64,
    /// The tokens the arm spent.
    pub tokens: u64,
}

/// One task of the run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TaskResult {
    /// The identifier of the task.
    pub task_id: String,
    /// The anchor of the task.
    pub anchor: AnchorRecord,
    /// The best answer of the task.
    pub best: BestRecord,
    /// The three arms of the task.
    pub arms: Vec<ArmRecord>,
}

/// One arm of the run, over every task.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ArmSummary {
    /// The arm of the comparison.
    pub arm: ArmName,
    /// The number of the answers the arm produced over every task.
    pub n: u32,
    /// The model every answer of the arm came from.
    pub model: String,
    /// The share of the answers that were equivalent, in percent.
    pub pct_equivalent: f64,
    /// The median reduction of the Buffer I/O, in percent.
    pub median_reduction: f64,
    /// The p90 reduction of the Buffer I/O, in percent.
    pub p90_reduction: f64,
    /// The 95 percent bootstrap confidence interval of the median reduction.
    pub median_reduction_ci: [f64; 2],
    /// What the arm cost, in US dollars.
    pub cost_usd: f64,
    /// The tokens the arm spent.
    pub tokens: u64,
}

/// The verdict of the decision rule of section 13.3.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Decision {
    /// The rule the verdict reads.
    pub rule: String,
    /// The first arm of the comparison.
    pub first_arm: ArmName,
    /// The second arm of the comparison.
    pub second_arm: ArmName,
    /// Whether the two arms are approximately equal.
    pub approximately_equal: bool,
    /// The gap of the two medians, in points.
    pub median_gap_points: f64,
    /// Whether the two intervals overlap.
    pub ci_overlap: bool,
}

/// The summary of the run, over every task.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Summary {
    /// The three arms of the run.
    pub arms: Vec<ArmSummary>,
    /// The verdict of the decision rule.
    pub decision: Decision,
}

/// The file of the results of the run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Results {
    /// The version of the shape of the file.
    pub schema_version: String,
    /// The moment the run wrote the file.
    pub generated_at: String,
    /// The provider of the model of the run.
    pub provider: String,
    /// The model of the run.
    pub model: String,
    /// The architecture of the runner that measured the run.
    pub arch: Arch,
    /// The digest of the image of the sandbox.
    pub image_digest: String,
    /// The version of PostgreSQL of the image.
    pub postgres_version: String,
    /// The tasks of the run.
    pub tasks: Vec<TaskResult>,
    /// The summary of the run.
    pub summary: Summary,
}

impl Results {
    /// The file of a run that measured nothing yet.
    #[must_use]
    pub fn empty(provider: &str, model: &str, arch: Arch) -> Self {
        Self {
            schema_version: SCHEMA_VERSION.to_string(),
            generated_at: String::new(),
            provider: provider.to_string(),
            model: model.to_string(),
            arch,
            image_digest: String::new(),
            postgres_version: String::new(),
            tasks: Vec::new(),
            summary: Summary {
                arms: Vec::new(),
                decision: Decision {
                    rule: DECISION_RULE.to_string(),
                    first_arm: ArmName::AgentLoop,
                    second_arm: ArmName::MinersBestOfN,
                    approximately_equal: false,
                    median_gap_points: 0.0,
                    ci_overlap: false,
                },
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use serde_json::Value;

    use super::{
        AnchorRecord, Arch, ArmName, ArmRecord, ArmSummary, BestRecord, Decision, EquivalentOn,
        Results, SCHEMA_VERSION, Summary, TaskResult,
    };

    #[test]
    fn the_empirical_names_of_the_arms_are_the_names_of_the_schema() {
        assert_eq!(ArmName::OneShotLlm.as_str(), "one_shot_llm");
        assert_eq!(ArmName::AgentLoop.as_str(), "agent_loop");
        assert_eq!(ArmName::MinersBestOfN.as_str(), "miners_best_of_n");
    }

    #[test]
    fn the_empirical_architecture_of_the_file_is_the_name_of_the_schema() {
        assert_eq!(Arch::X86_64.as_str(), "x86_64");
        assert_eq!(Arch::Arm64.as_str(), "arm64");
    }

    #[test]
    fn the_empirical_file_carries_the_provider_and_the_model() {
        let results = Results::empty("gemini", "gemini-2.5-flash", Arch::X86_64);
        assert_eq!(results.provider, "gemini", "the provider is named");
        assert_eq!(results.model, "gemini-2.5-flash", "the model is named");
        assert_eq!(
            results.schema_version, SCHEMA_VERSION,
            "the version is named"
        );
    }

    #[test]
    fn the_empirical_file_of_the_results_is_json() {
        let results = Results::empty("gemini", "gemini-2.5-flash", Arch::X86_64);
        let text = serde_json::to_string_pretty(&results).expect("the file is JSON");
        assert!(
            text.contains("\"arch\": \"x86_64\""),
            "the architecture is written as the schema names it"
        );
        assert!(
            text.contains("\"provider\": \"gemini\""),
            "the provider is written"
        );
        assert!(
            text.contains("\"model\": \"gemini-2.5-flash\""),
            "the model is written"
        );
    }

    /// The schema of the file of the results.
    fn schema() -> Value {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../docs/reference/results.schema.json");
        let text = std::fs::read_to_string(&path).expect("the schema of the file of the results");
        serde_json::from_str(&text).expect("the schema of the file of the results is JSON")
    }

    /// The names of the properties of a definition of the schema.
    fn properties_of(schema: &Value, definition: &str) -> Vec<String> {
        schema["$defs"][definition]["properties"]
            .as_object()
            .expect("the definition holds its properties")
            .keys()
            .cloned()
            .collect()
    }

    /// The names of the fields of a value of the file.
    fn fields_of(value: &Value) -> Vec<String> {
        value
            .as_object()
            .expect("the value holds its fields")
            .keys()
            .cloned()
            .collect()
    }

    /// The names of the required properties of a definition of the schema.
    fn required_of(schema: &Value, definition: &str) -> Vec<String> {
        schema["$defs"][definition]["required"]
            .as_array()
            .expect("the definition holds its required properties")
            .iter()
            .map(|name| name.as_str().expect("the name is a string").to_string())
            .collect()
    }

    /// Whether a definition of the schema and a value of the file hold the same names.
    fn assert_same(schema: &Value, definition: &str, value: &Value) {
        let mut properties = properties_of(schema, definition);
        let mut fields = fields_of(value);
        properties.sort();
        fields.sort();
        assert_eq!(
            properties, fields,
            "the definition {definition} holds the fields of the file"
        );
        let mut required = required_of(schema, definition);
        required.sort();
        assert_eq!(
            properties, required,
            "every property of {definition} is required"
        );
    }

    /// The file of the results of a run of one task.
    fn results_of_one_task() -> Results {
        let mut results = Results::empty("gemini", "gemini-2.5-flash", Arch::X86_64);
        results.generated_at = "2026-12-12T00:00:00Z".to_string();
        results.image_digest = "sha256:0f766e".to_string();
        results.postgres_version = "16".to_string();
        results.tasks = vec![TaskResult {
            task_id: "tpch_q18_large_volume".to_string(),
            anchor: AnchorRecord {
                buffers: 10_000,
                cost: 1_000.0,
                sql: "SELECT 1".to_string(),
            },
            best: BestRecord {
                sql: "SELECT 2".to_string(),
                indexes: vec!["CREATE INDEX px_1 ON t (a)".to_string()],
                buffers: 5_000,
                cost: 500.0,
                equivalent_on: EquivalentOn {
                    param_sets: 3,
                    instances: 3,
                },
            },
            arms: vec![arm_record()],
        }];
        results.summary = Summary {
            arms: vec![arm_summary()],
            decision: Decision {
                rule: super::DECISION_RULE.to_string(),
                first_arm: ArmName::AgentLoop,
                second_arm: ArmName::MinersBestOfN,
                approximately_equal: true,
                median_gap_points: 0.0,
                ci_overlap: true,
            },
        };
        results
    }

    /// The record of one arm of one task.
    fn arm_record() -> ArmRecord {
        ArmRecord {
            arm: ArmName::AgentLoop,
            n: 1,
            model: "gemini-2.5-flash".to_string(),
            pct_equivalent: 100.0,
            median_reduction: 50.0,
            p90_reduction: 50.0,
            median_reduction_ci: [50.0, 50.0],
            cost_usd: 0.0,
            tokens: 1_000,
        }
    }

    /// The summary of one arm of the run.
    fn arm_summary() -> ArmSummary {
        ArmSummary {
            arm: ArmName::AgentLoop,
            n: 1,
            model: "gemini-2.5-flash".to_string(),
            pct_equivalent: 100.0,
            median_reduction: 50.0,
            p90_reduction: 50.0,
            median_reduction_ci: [50.0, 50.0],
            cost_usd: 0.0,
            tokens: 1_000,
        }
    }

    #[test]
    fn the_empirical_file_of_the_results_holds_the_fields_of_the_schema() {
        let schema = schema();
        let results = serde_json::to_value(results_of_one_task()).expect("the file is JSON");
        let mut properties: Vec<String> = schema["properties"]
            .as_object()
            .expect("the schema holds its properties")
            .keys()
            .cloned()
            .collect();
        let mut fields = fields_of(&results);
        properties.sort();
        fields.sort();
        assert_eq!(
            properties, fields,
            "the schema holds the fields of the file of the results"
        );
        let mut required: Vec<String> = schema["required"]
            .as_array()
            .expect("the schema holds its required properties")
            .iter()
            .map(|name| name.as_str().expect("the name is a string").to_string())
            .collect();
        required.sort();
        assert_eq!(
            properties, required,
            "every property of the file of the results is required"
        );
    }

    #[test]
    fn the_empirical_definitions_of_the_schema_hold_the_fields_of_the_file() {
        let schema = schema();
        let results = serde_json::to_value(results_of_one_task()).expect("the file is JSON");
        assert_same(&schema, "AnchorRecord", &results["tasks"][0]["anchor"]);
        assert_same(&schema, "BestRecord", &results["tasks"][0]["best"]);
        assert_same(
            &schema,
            "EquivalentOn",
            &results["tasks"][0]["best"]["equivalent_on"],
        );
        assert_same(&schema, "ArmRecord", &results["tasks"][0]["arms"][0]);
        assert_same(&schema, "TaskResult", &results["tasks"][0]);
        assert_same(&schema, "ArmSummary", &results["summary"]["arms"][0]);
        assert_same(&schema, "Decision", &results["summary"]["decision"]);
        assert_same(&schema, "Summary", &results["summary"]);
    }

    #[test]
    fn the_empirical_names_of_the_arms_are_the_names_of_the_schema_of_the_file() {
        let schema = schema();
        let names: Vec<String> = schema["$defs"]["ArmName"]["enum"]
            .as_array()
            .expect("the schema holds the names of the arms")
            .iter()
            .map(|name| name.as_str().expect("the name is a string").to_string())
            .collect();
        assert_eq!(
            names,
            vec![
                ArmName::OneShotLlm.as_str(),
                ArmName::AgentLoop.as_str(),
                ArmName::MinersBestOfN.as_str()
            ],
            "the schema holds the three arms of the section"
        );
        let architectures: Vec<String> = schema["$defs"]["Arch"]["enum"]
            .as_array()
            .expect("the schema holds the architectures")
            .iter()
            .map(|name| name.as_str().expect("the name is a string").to_string())
            .collect();
        assert_eq!(
            architectures,
            vec![Arch::X86_64.as_str(), Arch::Arm64.as_str()],
            "the schema holds the two architectures"
        );
    }
}

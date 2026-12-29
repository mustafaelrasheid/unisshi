use serde::Deserialize;

#[derive(Clone)]
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Check {
	pub prompt: String,
	pub item: String,
	pub expected: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Query {
	pub prompt: String,
	pub item: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Template {
	pub checks: Option<Vec<Check>>,
	pub queries: Option<Vec<Query>>,
}

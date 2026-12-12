pub(super) trait EnvSource {
    fn get(&self, key: &str) -> Option<String>;
}

pub(super) struct ProcessEnv;

impl EnvSource for ProcessEnv {
    fn get(&self, key: &str) -> Option<String> {
        std::env::var(key).ok()
    }
}

pub(super) fn parse_i64(env: &impl EnvSource, key: &str) -> Option<i64> {
    env.get(key).and_then(|value| ind_config::parse_i64(&value))
}

pub(super) fn parse_bool(env: &impl EnvSource, key: &str) -> Option<bool> {
    env.get(key)
        .and_then(|value| ind_config::parse_bool(&value))
}

pub(super) fn parse_csv(env: &impl EnvSource, key: &str) -> Option<Vec<String>> {
    env.get(key).map(|value| {
        value
            .split(',')
            .flat_map(|part| part.split_whitespace())
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(ToOwned::to_owned)
            .collect()
    })
}

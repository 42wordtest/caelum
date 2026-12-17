pub(super) mod artifact;
mod install;
mod provision;

pub(super) fn quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

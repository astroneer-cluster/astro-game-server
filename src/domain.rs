pub(crate) fn build_version(first_line: &str) -> Option<&str> {
    let version = first_line
        .strip_prefix('\u{feff}')
        .unwrap_or(first_line)
        .trim()
        .split(|character: char| character == '-' || character.is_whitespace())
        .next()?;

    let mut components = version.split('.');
    let first = components.next()?;
    let second = components.next()?;
    [first, second]
        .into_iter()
        .chain(components)
        .all(|component| {
            !component.is_empty() && component.bytes().all(|byte| byte.is_ascii_digit())
        })
        .then_some(version)
}
pub(crate) mod console;

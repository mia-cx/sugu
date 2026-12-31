/// Actor, start, end and status.
pub type Line = (String, u32, u32, String);

/// Yield open script numbers in the inclusive interval.
pub fn open_rows(lines: &[Line], first: usize, last: usize) -> impl Iterator<Item = usize> {
    (first..=last).filter(|number| lines[number - 1].3 == "open")
}

/// Return the selected row or the reason it is unavailable.
pub fn locate(lines: &[Line], number: i64) -> Result<usize, &str> {
    if number < 1 || number > lines.len() as i64 {
        return Err("missing");
    }
    let row = number as usize;
    match lines[row - 1].3.as_str() {
        "open" => Ok(row),
        status => Err(status),
    }
}

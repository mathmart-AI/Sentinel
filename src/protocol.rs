use crate::model::AdminTask;

// Only bounded ASCII hex frames travel over the authenticated local pipe.
// The decoded enum has no
// executable, path, arbitrary flags or generic "run this" operation.
pub const LIMIT: usize = 10_000;

pub fn encode(task: &AdminTask) -> Result<String, String> {
    task.validate()?;
    let data = serde_json::to_vec(task).map_err(|e| e.to_string())?;
    Ok(data.iter().map(|b| format!("{b:02x}")).collect())
}

pub fn decode(request: &str) -> Result<AdminTask, String> {
    let invalid = "Commande de maintenance invalide.";
    if request.len() > LIMIT
        || !request.len().is_multiple_of(2)
        || !request.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err(invalid.into());
    }
    let data = (0..request.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&request[i..i + 2], 16))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| invalid)?;
    let task: AdminTask = serde_json::from_slice(&data).map_err(|_| invalid)?;
    task.validate()?;
    Ok(task)
}

pub fn frame(reader: &mut impl std::io::BufRead, limit: usize) -> Result<Option<String>, String> {
    use std::io::{BufRead, Read};
    let mut line = String::new();
    if reader
        .take(limit as u64 + 1)
        .read_line(&mut line)
        .map_err(|e| e.to_string())?
        == 0
    {
        return Ok(None);
    }
    if line.pop() != Some('\n') || line.is_empty() {
        return Err("Message administrateur incomplet ou trop long.".into());
    }
    Ok(Some(line))
}

#[test]
fn bounded_frames_preserve_the_next_action_and_reject_partial_input() {
    let mut stream = &b"1234\nAB\n"[..];
    assert_eq!(frame(&mut stream, 4).unwrap().as_deref(), Some("1234"));
    assert_eq!(frame(&mut stream, 2).unwrap().as_deref(), Some("AB"));
    assert!(frame(&mut stream, 4).unwrap().is_none());
    for input in ["12345\n", "123", "\n"] {
        assert!(frame(&mut input.as_bytes(), 4).is_err());
    }
}

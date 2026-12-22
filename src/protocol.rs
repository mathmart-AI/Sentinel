use crate::model::AdminTask;

// The command line only contains ASCII hex. The decoded enum has no
// executable, path, arbitrary flags or generic "run this" operation.
pub fn encode(task: &AdminTask) -> Result<String, String> {
    task.validate()?;
    let data = serde_json::to_vec(task).map_err(|e| e.to_string())?;
    Ok(data.iter().map(|b| format!("{b:02x}")).collect())
}

pub fn decode(request: &str) -> Result<AdminTask, String> {
    let invalid = "Commande de maintenance invalide.";
    if request.len() > 10_000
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

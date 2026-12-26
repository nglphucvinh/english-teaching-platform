use super::*;
use ielts_feedback::{Marking, Released};
use sqlx::types::Json as DbJson;

// Called only on teacher return. Approval is per request, never restored from a draft.
pub(super) fn release(
    marking: Marking,
    approved: bool,
) -> Result<Option<DbJson<Released>>, StatusCode> {
    if !marking.complete() || (marking.has_rubric() && !approved) {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }
    if marking == Marking::default() {
        return Ok(None);
    }
    Ok(Some(DbJson(Released {
        estimates: marking.estimates(),
        marking,
    })))
}

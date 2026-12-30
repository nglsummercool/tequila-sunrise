use super::*;

/// (The tests that went by the row of the title's own code are left out here with it: [`BODY`] is its hash.)
#[test]
fn the_long_job_calls_the_body() {
    assert_eq!(LONG_JOB.1[1..], ((LONG_JOB.2 as i64 - LONG_JOB.0 as i64 - 5) as i32).to_le_bytes());
    assert_ne!(hash_of(&[0; BODY_LEN]), BODY);
}

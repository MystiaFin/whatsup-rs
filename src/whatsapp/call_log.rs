use whatsapp_rust::prelude::wa;
use whatsapp_rust::types::call::{CallEndedElsewhere, ElsewhereOutcome, MissedCall};
use whatsapp_rust::types::events::CallLogSync;

use super::content::to_seconds;
use crate::store::{CallOutcome, NewCall, OWN_NUMBER, Store};

// every record of the phone. from_me is none when only the record can tell, and the
// is_incoming in it is wrong in one half of them, so whoever began the call decides
pub fn read_record(record: &wa::CallLogRecord, from_me: Option<bool>, store: &Store) -> Option<NewCall> {
    let own = store.setting(OWN_NUMBER).ok().flatten();
    let own = own.map(|number| format!("{number}@s.whatsapp.net"));

    read_with(record, from_me, own.as_deref(), &|id| store.resolve(id).unwrap_or_else(|_| id.into()))
}

// the same without a store, while its file is brought up to date
pub fn read_with(
    record: &wa::CallLogRecord,
    from_me: Option<bool>,
    own: Option<&str>,
    resolve: &dyn Fn(&str) -> String,
) -> Option<NewCall> {
    use wa::call_log_record::CallResult;

    // it has not taken place
    if matches!(record.call_result, Some(CallResult::UPCOMING | CallResult::INVALID)) {
        return None;
    }

    let plain = |id: &str| resolve(&without_device(id));
    let creator = record.call_creator_jid.as_deref().filter(|id| !id.is_empty()).map(plain);
    let from_me = from_me.or_else(|| Some(creator.as_deref()? == own?));

    let is_someone_else = |id: &String| {
        Some(id.as_str()) != own && !(from_me == Some(true) && creator.as_ref() == Some(id))
    };
    let mut participants = record.participants.iter().filter_map(|person| person.user_jid.as_deref());
    let chat = match (&record.group_jid, &creator) {
        (Some(group), _) if !group.is_empty() => Some(plain(group)),
        (_, Some(creator)) if from_me != Some(true) => Some(creator.clone()),
        _ => participants.find_map(|id| Some(plain(id)).filter(is_someone_else)),
    };

    let outcome = match record.call_result {
        Some(CallResult::CONNECTED | CallResult::ACCEPTEDELSEWHERE | CallResult::ONGOING) => CallOutcome::Answered,
        Some(CallResult::REJECTED) => CallOutcome::Declined,
        _ => CallOutcome::Missed,
    };

    Some(NewCall {
        id: record.call_id.clone().filter(|id| !id.is_empty())?,
        chat,
        from_me,
        is_video: record.is_video == Some(true),
        started_at: record.start_time.map_or(0, to_seconds),
        seconds: read_length(record.duration),
        outcome,
        is_elsewhere: record.call_result == Some(CallResult::ACCEPTEDELSEWHERE),
    })
}

// "1:2@s.whatsapp.net" is the second device of somebody
fn without_device(id: &str) -> String {
    match id.split_once('@') {
        Some((user, server)) => format!("{}@{server}", user.split(':').next().unwrap_or(user)),
        None => String::from(id),
    }
}

pub fn read_length(seconds: Option<i64>) -> Option<u32> {
    seconds.and_then(|seconds| u32::try_from(seconds).ok()).filter(|seconds| *seconds > 0)
}

// the direction and the id of the event are right, those in the record can be missing
pub fn read_sync(sync: &CallLogSync, store: &Store) -> Option<NewCall> {
    let mut record = (*sync.record).clone();

    record.call_id = Some(sync.call_id.clone());
    record.call_creator_jid = Some(sync.call_creator_jid.to_non_ad_string());

    let call = read_record(&record, Some(sync.from_me), store)?;

    // without a time it would stand at the end of all calls
    let started_at = if call.started_at > 0 { call.started_at } else { sync.timestamp.as_secs() };

    Some(NewCall { started_at, ..call })
}

pub fn read_missed(call: &MissedCall) -> NewCall {
    NewCall {
        id: call.call_id.clone(),
        chat: Some(call.from.to_non_ad_string()),
        from_me: Some(false),
        started_at: call.timestamp.as_secs(),
        ..NewCall::default()
    }
}

pub fn read_ended_elsewhere(call: &CallEndedElsewhere) -> NewCall {
    let outcome = match call.outcome {
        ElsewhereOutcome::Rejected => CallOutcome::Declined,
        _ => CallOutcome::Answered,
    };

    NewCall {
        id: call.call_id.clone(),
        chat: Some(call.from.to_non_ad_string()),
        from_me: Some(false),
        started_at: call.timestamp.as_secs(),
        outcome,
        is_elsewhere: outcome == CallOutcome::Answered,
        ..NewCall::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    use wa::call_log_record::{CallResult, ParticipantInfo};

    const ME: &str = "9@s.whatsapp.net";
    const FRIEND: &str = "1@s.whatsapp.net";

    fn record(creator: Option<&str>, participant: &str) -> wa::CallLogRecord {
        let mut person = ParticipantInfo::default();
        person.user_jid = Some(participant.into());

        let mut record = wa::CallLogRecord::default();
        record.call_id = Some("A".into());
        record.call_creator_jid = creator.map(String::from);
        record.participants = vec![person];
        record.call_result = Some(CallResult::CONNECTED);
        record.duration = Some(70);
        record.start_time = Some(1_700_000_000_000);

        record
    }

    #[test]
    fn whoever_began_decides_the_direction() {
        let store = Store::open(Path::new(":memory:")).unwrap();
        store.set_setting(OWN_NUMBER, "9").unwrap();
        store.link_ids("7@lid", FRIEND).unwrap();

        let direction = |record: &wa::CallLogRecord, from_me| {
            let call = read_record(record, from_me, &store).unwrap();

            (call.from_me, call.chat)
        };
        let friend = || Some(String::from(FRIEND));

        for claim in [None, Some(true), Some(false)] {
            let mut mine = record(Some("9:3@s.whatsapp.net"), FRIEND);
            mine.is_incoming = claim;
            assert_eq!(direction(&mine, None), (Some(true), friend()));

            let mut theirs = record(Some("7@lid"), ME);
            theirs.is_incoming = claim;
            assert_eq!(direction(&theirs, None), (Some(false), friend()));
        }

        // my hidden id is known to the event only
        assert_eq!(direction(&record(Some("8@lid"), FRIEND), Some(true)), (Some(true), friend()));
        assert_eq!(direction(&record(None, FRIEND), None), (None, friend()));
    }

    #[test]
    fn a_record_says_how_it_went() {
        let store = Store::open(Path::new(":memory:")).unwrap();
        let mut record = record(Some(FRIEND), FRIEND);
        let call = read_record(&record, None, &store).unwrap();
        assert_eq!((call.outcome, call.seconds, call.started_at), (CallOutcome::Answered, Some(70), 1_700_000_000));

        record.call_result = Some(CallResult::REJECTED);
        assert_eq!(read_record(&record, None, &store).unwrap().outcome, CallOutcome::Declined);

        record.call_result = Some(CallResult::UPCOMING);
        assert_eq!(read_record(&record, None, &store), None);
    }
}

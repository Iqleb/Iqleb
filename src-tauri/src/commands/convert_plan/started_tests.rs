use std::path::Path;
use std::sync::Mutex;

use iqleb_core::ConversionCancellation;

use super::*;

#[derive(Debug, PartialEq)]
enum Event {
    Started(usize),
    Done(usize),
}

fn events(items: &[PlanItem], jobs: usize, cancel_after_first: bool) -> Vec<Event> {
    let known = KnownOutputs::default();
    let cancellation = ConversionCancellation::new();
    let events = Mutex::new(Vec::new());
    let sink = BatchSink {
        known: &known,
        cancellation: &cancellation,
        emit: &|outcome| {
            let index = serde_json::to_value(outcome).unwrap()["index"].as_u64();
            events
                .lock()
                .unwrap()
                .push(Event::Done(index.unwrap() as usize));
            if cancel_after_first {
                cancellation.cancel();
            }
        },
    };
    let template = PlanTemplate {
        codec: "snappy".into(),
        row_group_size: 122_880,
        jobs,
        ..PlanTemplate::default()
    };
    template
        .convert(items, &Saving::default(), None, &sink, &|index| {
            events.lock().unwrap().push(Event::Started(index));
        })
        .unwrap();
    events.into_inner().unwrap()
}

fn items(dir: &Path, count: usize) -> Vec<PlanItem> {
    (0..count)
        .map(|index| {
            let input = dir.join(format!("f{index}.csv"));
            std::fs::write(&input, "id,name\n1,Ada\n").unwrap();
            PlanItem {
                input: input.display().to_string(),
                to: "json".into(),
            }
        })
        .collect()
}

#[test]
fn every_item_starts_once_before_it_is_done_also_when_it_fails() {
    let dir = tempfile::tempdir().unwrap();
    let mut items = items(dir.path(), 12);
    items[3].to = "webp".into();
    std::fs::remove_file(&items[7].input).unwrap();

    let events = events(&items, 4, false);

    assert_eq!(events.len(), 2 * items.len());
    for index in 0..items.len() {
        let started = events.iter().position(|e| *e == Event::Started(index));
        let done = events.iter().position(|e| *e == Event::Done(index));
        assert!(started.is_some() && started < done, "{index}: {events:?}");
    }
}

#[test]
fn an_item_cancelled_in_the_queue_is_done_without_starting() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(
        events(&items(dir.path(), 3), 1, true),
        [
            Event::Started(0),
            Event::Done(0),
            Event::Done(1),
            Event::Done(2)
        ]
    );
}

#[test]
fn the_event_names_its_run_and_item() {
    let event = PlanFileStarted {
        operation_id: "op".into(),
        index: 2,
    };
    assert_eq!(
        serde_json::to_value(event).unwrap(),
        serde_json::json!({ "operationId": "op", "index": 2 })
    );
}

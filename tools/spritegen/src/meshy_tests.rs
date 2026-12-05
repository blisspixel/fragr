use std::cell::RefCell;
use std::collections::VecDeque;

use super::*;
use crate::test_support::TestDir;
use crate::Response;

fn check(
    transport: &dyn Transport,
    key: &str,
    required: u64,
    ledger: Option<&Ledger>,
) -> Result<CreditCheck, Error> {
    let dir = TestDir::new();
    check_with_hold(transport, key, required, ledger, &dir.0.join("hold.json"))
}

struct Fake {
    replies: RefCell<VecDeque<Result<Response, Error>>>,
    sent: RefCell<Vec<Request>>,
    downloads: RefCell<Vec<String>>,
    bytes: Vec<u8>,
    ledger: Option<PathBuf>,
}

impl Fake {
    fn new(values: Vec<Value>) -> Self {
        Self {
            replies: RefCell::new(
                values
                    .into_iter()
                    .map(|v| {
                        Ok(Response {
                            retry_after_seconds: None,
                            status: 200,
                            body: v.to_string(),
                        })
                    })
                    .collect(),
            ),
            sent: RefCell::new(Vec::new()),
            downloads: RefCell::new(Vec::new()),
            bytes: glb(json!({"asset":{"version":"2.0"}})),
            ledger: None,
        }
    }
    fn posts(&self) -> usize {
        self.sent
            .borrow()
            .iter()
            .filter(|r| r.method == Method::Post)
            .count()
    }
}

impl Transport for Fake {
    fn send(&self, _: &str, request: &Request) -> Result<Response, Error> {
        if request.method == Method::Post {
            if let Some(path) = &self.ledger {
                assert!(
                    std::fs::metadata(path.join("ledger.jsonl")).unwrap().len() > 0,
                    "POST preceded durable reserve"
                );
                assert!(
                    Ledger::open(path).is_err(),
                    "POST must retain the account ledger lock"
                );
            }
        }
        self.sent.borrow_mut().push(request.clone());
        self.replies
            .borrow_mut()
            .pop_front()
            .expect("unexpected request")
    }
    fn download(&self, url: &str) -> Result<Vec<u8>, Error> {
        self.downloads.borrow_mut().push(url.into());
        Ok(self.bytes.clone())
    }
}

fn glb(value: Value) -> Vec<u8> {
    let mut text = value.to_string().into_bytes();
    while !text.len().is_multiple_of(4) {
        text.push(b' ');
    }
    let mut bytes = b"glTF".to_vec();
    bytes.extend(2_u32.to_le_bytes());
    bytes.extend((20_u32 + text.len() as u32).to_le_bytes());
    bytes.extend((text.len() as u32).to_le_bytes());
    bytes.extend(b"JSON");
    bytes.extend(text);
    bytes
}

fn spec(dir: &TestDir, ids: &[&str]) -> Spec {
    Spec {
        out_dir: dir.0.clone(),
        external_hold: dir.0.join("hold.json"),
        jobs: ids
            .iter()
            .map(|id| JobSpec {
                id: (*id).into(),
                stage: JobStage::Image {
                    ai_model: "meshy-7.1".into(),
                    image_url: "https://example.com/reference.png".into(),
                    geometry_resolution: "2k".into(),
                    texture_resolution: "4k".into(),
                    target_polycount: 12000,
                    pose_mode: "a-pose".into(),
                },
            })
            .collect(),
    }
}

fn completed(id: &str) -> Value {
    json!({"id": id,"type":"image-to-3d","status":"SUCCEEDED","consumed_credits":35,"output":{"model_urls":{"glb":"https://assets.meshy.ai/task/model.glb?Expires=123"}}})
}
fn run(fake: &Fake, spec: &Spec, credits: u64, cap: Option<f64>) -> Result<(), Error> {
    generate(
        fake,
        "private-key",
        spec,
        credits,
        cap,
        &mut Vec::new(),
        &mut |_| {},
    )
}

#[test]
fn balance_details_preserve_legacy_unknown_and_explicit_no_reset() {
    let legacy = check(&Fake::new(vec![json!({"balance":1900})]), "key", 0, None).unwrap();
    assert_eq!(legacy.monthly_credits, None);
    assert_eq!(legacy.permanent_credits, None);
    assert!(!legacy.monthly_reset_reported);
    let fake = Fake::new(vec![json!({"balance":50, "monthly_credits":1800,
        "permanent_credits":100, "monthly_resets_at":1793491200000_u64})]);
    let limited = check(&fake, "key", 51, None).unwrap();
    assert!(
        !limited.sufficient,
        "member balance, not pool sum, gates spending"
    );
    assert_eq!(limited.monthly_credits, Some(1800));
    assert_eq!(limited.permanent_credits, Some(100));
    assert_eq!(limited.monthly_resets_at, Some(1793491200000));
    assert!(limited.monthly_reset_reported);
    assert_eq!(fake.posts(), 0);
    let no_reset = check(
        &Fake::new(vec![json!({"balance":0,"monthly_resets_at":null})]),
        "key",
        0,
        None,
    )
    .unwrap();
    assert!(no_reset.monthly_reset_reported);
    assert_eq!(no_reset.monthly_resets_at, None);
}

#[test]
fn balance_rejects_malformed_detail_without_echoing_provider_data() {
    for field in ["monthly_credits", "permanent_credits", "monthly_resets_at"] {
        for bad in [json!(-1), json!(1.5), json!("private-key"), json!({})] {
            let mut value = json!({"balance":1900});
            value[field] = bad;
            let error = balance(&Fake::new(vec![value]), "key").unwrap_err();
            assert!(!error.to_string().contains("private-key"));
        }
    }
    assert!(balance(
        &Fake::new(vec![json!({"balance":1,"monthly_credits":null})]),
        "key"
    )
    .is_err());
}

#[test]
fn model_spec_cannot_override_the_account_carry_path() {
    let value = json!({"out_dir":"some/new/directory","jobs":[{"id":"new","kind":"rig","input_task_id":"task-a","height_meters":1.8}]});
    let parsed = parse_spec(&value.to_string()).unwrap();
    assert_eq!(parsed.external_hold, PathBuf::from(ACCOUNT_HOLD));
    let mut bypass = value;
    bypass["external_hold"] = json!("missing-hold.json");
    assert!(parse_spec(&bypass.to_string()).is_err());
}

#[test]
fn external_hold_is_durable_and_gates_check_and_generation() {
    let dir = TestDir::new();
    retain_external_hold(
        &dir.0.join("hold.json"),
        15,
        "Historical uncertain hold; original raw ledger missing after migration",
    )
    .unwrap();
    assert!(retain_external_hold(&dir.0.join("hold.json"), 1, "replacement").is_err());
    let ledger = Ledger::open(&dir.0).unwrap();
    assert_eq!(
        ledger.jobs().count(),
        0,
        "carry hold never invents provider tasks"
    );
    let result = check_with_hold(
        &Fake::new(vec![json!({"balance":40})]),
        "key",
        35,
        Some(&ledger),
        &dir.0.join("hold.json"),
    )
    .unwrap();
    assert_eq!(result.pending_local_credits, 0);
    assert_eq!(result.external_held_credits, 15);
    assert!(!result.sufficient);
    drop(ledger);
    let fake = Fake::new(vec![json!({"balance":40})]);
    assert!(run(&fake, &spec(&dir, &["new-stage"]), 35, Some(0.70)).is_err());
    assert_eq!(fake.posts(), 0);
    let other = TestDir::new();
    let mut changed_output = spec(&other, &["fresh-output"]);
    changed_output.external_hold = dir.0.join("hold.json");
    let fake = Fake::new(vec![json!({"balance":40})]);
    assert!(run(&fake, &changed_output, 35, Some(0.70)).is_err());
    assert_eq!(
        fake.posts(),
        0,
        "new output directory cannot bypass account carry"
    );
    let fake = Fake::new(vec![]);
    assert!(run(&fake, &changed_output, 35, Some(crate::HARD_CAP_USD + 0.01)).is_err());
    assert!(
        fake.sent.borrow().is_empty(),
        "hard dollar ceiling precedes API"
    );
    let no_ledger = check_with_hold(
        &Fake::new(vec![json!({"balance":40})]),
        "key",
        35,
        None,
        &dir.0.join("hold.json"),
    )
    .unwrap();
    assert!(
        !no_ledger.sufficient,
        "no --out still retains account carry"
    );
}

#[test]
fn external_hold_corruption_refuses_new_paid_stage() {
    let dir = TestDir::new();
    for (credits, reason) in [
        (0, "why"),
        (1_000_001, "why"),
        (15, ""),
        (15, "line\nbreak"),
    ] {
        assert!(retain_external_hold(&dir.0.join("hold.json"), credits, reason).is_err());
    }
    for bytes in [
        "broken".into(),
        "x".repeat(4097),
        json!({"schema":2,"credits":15,"reason":"history"}).to_string(),
        json!({"schema":1,"credits":0,"reason":"history"}).to_string(),
    ] {
        std::fs::write(dir.0.join("hold.json"), bytes).unwrap();
        let fake = Fake::new(vec![json!({"balance":1900})]);
        assert!(run(&fake, &spec(&dir, &["new-stage"]), 35, Some(0.70)).is_err());
        assert_eq!(fake.posts(), 0);
    }
}

#[test]
fn balance_is_free_strict_and_does_not_echo_errors() {
    let fake = Fake::new(vec![json!({"balance":3100})]);
    let result = check(&fake, "private-key", 150, None).unwrap();
    assert!(result.sufficient);
    assert_eq!(result.available_api_credits, 3100);
    assert_eq!(fake.posts(), 0);
    for value in [
        json!({"balance":-1}),
        json!({"balance":"100"}),
        json!({"balance":1.5}),
        json!({}),
        json!({"balance":null}),
    ] {
        assert!(balance(&Fake::new(vec![value]), "private-key").is_err());
    }
    assert_eq!(
        balance(&Fake::new(vec![json!({"balance":0})]), "key").unwrap(),
        0
    );
    assert!(
        !check(&Fake::new(vec![json!({"balance":0})]), "key", 1, None)
            .unwrap()
            .sufficient
    );
    for response in [
        Ok(Response {
            retry_after_seconds: None,
            status: 401,
            body: "private-key".into(),
        }),
        Err(Error::Transport("private-key".into())),
        Ok(Response {
            retry_after_seconds: None,
            status: 200,
            body: "private-key".into(),
        }),
        Ok(Response {
            retry_after_seconds: None,
            status: 200,
            body: "x".repeat(4 * 1024 * 1024 + 1),
        }),
    ] {
        let fake = Fake::new(vec![]);
        fake.replies.borrow_mut().push_back(response);
        assert!(!balance(&fake, "private-key")
            .unwrap_err()
            .to_string()
            .contains("private-key"));
    }
}

#[test]
fn credentials_are_alias_aware_bounded_and_never_echoed() {
    let dir = TestDir::new();
    let path = dir.0.join(".env");
    for text in [
        "# hi\nmeshy=abc",
        "export MESHY_API_KEY='abc'\n",
        "meshy=abc\nMESHY_API_KEY=abc",
    ] {
        std::fs::write(&path, text).unwrap();
        assert_eq!(read_credential(&path).unwrap(), "abc");
    }
    for text in [
        "meshy=abc\nMESHY_API_KEY=private-key",
        "meshy=",
        "meshy='private-key with space'",
        "meshy=\t",
    ] {
        std::fs::write(&path, text).unwrap();
        let error = read_credential(&path).unwrap_err();
        assert!(!error.to_string().contains("private-key"));
    }
    std::fs::write(&path, "meshy=".to_owned() + &"x".repeat(513)).unwrap();
    assert!(read_credential(&path).is_err());
    std::fs::write(&path, "x".repeat(65537)).unwrap();
    assert!(read_credential(&path).is_err());
    assert!(read_credential(&dir.0.join("missing")).is_err());
}

#[test]
fn origins_and_recovery_ids_are_bound_to_the_stage() {
    assert_eq!(
        status_request_id(
            "meshy/rigging",
            &status_url("meshy/rigging", "task-1").unwrap()
        )
        .unwrap(),
        "task-1"
    );
    for url in [
        "http://api.meshy.ai/openapi/v2/balance",
        "https://api.meshy.ai.evil/openapi/v2/balance",
        "https://api.meshy.ai:444/openapi/v2/balance",
        "https://a@api.meshy.ai/openapi/v2/balance",
        "https://api.meshy.ai/openapi/v2/balance?key=x",
        "https://api.meshy.ai/not-api",
        "https://api.meshy.ai/openapi/v1/balance",
        "https://api.meshy.ai/openapi/v2/balance#x",
    ] {
        assert!(validate_api_url(url).is_err());
    }
    assert!(status_url("other", "task").is_err());
    assert!(status_url("meshy/rigging", "../task").is_err());
    assert!(status_request_id(
        "meshy/rigging",
        "https://api.meshy.ai/openapi/v1/image-to-3d/task"
    )
    .is_err());
    assert!(status_request_id(
        "meshy/rigging",
        "https://api.meshy.ai/openapi/v1/rigging/task/other"
    )
    .is_err());
}

#[test]
fn exact_pricing_and_unknown_parameters_are_validated_locally() {
    let dir = TestDir::new();
    let valid = json!({"out_dir":dir.0,"jobs":[{"id":"model","kind":"image","image_url":"https://example.com/image.png","geometry_resolution":"2k","texture_resolution":"4k","target_polycount":12000,"pose_mode":"a-pose"}]});
    let parsed = parse_spec(&valid.to_string()).unwrap();
    assert_eq!(parsed.jobs[0].priced().unwrap().1, 35);
    let mut base = valid.clone();
    base["jobs"][0]["geometry_resolution"] = json!("standard");
    assert_eq!(
        parse_spec(&base.to_string()).unwrap().jobs[0]
            .priced()
            .unwrap()
            .1,
        30
    );
    base["jobs"][0]["ai_model"] = json!("meshy-t2");
    let (identity, credits) = parse_spec(&base.to_string()).unwrap().jobs[0]
        .priced()
        .unwrap();
    assert_eq!(credits, 15);
    assert!(identity.request["params"].get("model_type").is_none());
    assert_eq!(identity.request["params"]["texture_model"], "meshy-7");
    assert!(identity.request["params"].get("should_remesh").is_none());
    assert!(identity.request["params"]
        .get("image_enhancement")
        .is_none());
    base["jobs"][0]["geometry_resolution"] = json!("4k");
    assert!(parse_spec(&base.to_string()).is_err());
    base["jobs"][0]["geometry_resolution"] = json!("standard");
    base["jobs"][0]["target_polycount"] = json!(15001);
    assert!(parse_spec(&base.to_string()).is_err());
    for (field, value) in [
        ("target_polycount", json!(99)),
        ("pose_mode", json!("standing")),
        ("texture_resolution", json!("8k")),
        ("geometry_resolution", json!("latest")),
        ("image_url", json!("http://example.com/x")),
        ("unknown", json!(true)),
        ("id", json!("../file")),
    ] {
        let mut bad = valid.clone();
        bad["jobs"][0][field] = value;
        assert!(parse_spec(&bad.to_string()).is_err(), "{field}");
    }
    for bad in [
        "{}".into(),
        "private-key".into(),
        "x".repeat(256 * 1024 + 1),
        json!({"out_dir":"","jobs":[]}).to_string(),
    ] {
        assert!(parse_spec(&bad).is_err());
    }
    let mut duplicate = valid.clone();
    duplicate["jobs"]
        .as_array_mut()
        .unwrap()
        .push(valid["jobs"][0].clone());
    assert!(parse_spec(&duplicate.to_string()).is_err());
    let rig = json!({"out_dir":dir.0,"jobs":[{"id":"rig","kind":"rig","input_task_id":"task","height_meters":1.8}]});
    assert_eq!(
        parse_spec(&rig.to_string()).unwrap().jobs[0]
            .priced()
            .unwrap()
            .1,
        5
    );
    let mut bad = rig;
    bad["jobs"][0]["height_meters"] = json!(0.1);
    assert!(parse_spec(&bad.to_string()).is_err());
}

#[test]
fn caps_and_whole_batch_balance_precede_any_post() {
    let dir = TestDir::new();
    let spec = spec(&dir, &["a", "b"]);
    for (credits, cap) in [
        (0, Some(5.0)),
        (MAX_CREDITS + 1, Some(5.0)),
        (150, None),
        (150, Some(crate::HARD_CAP_USD + 0.01)),
        (35, Some(5.0)),
        (150, Some(1.0)),
    ] {
        let fake = Fake::new(vec![]);
        assert!(run(&fake, &spec, credits, cap).is_err());
        assert_eq!(fake.posts(), 0);
    }
    let fake = Fake::new(vec![json!({"balance":69})]);
    assert!(run(&fake, &spec, 150, Some(3.0)).is_err());
    assert_eq!(fake.posts(), 0);
    let fake = Fake::new(vec![json!({"balance":100}), json!({"balance":34})]);
    assert!(run(&fake, &spec, 150, Some(3.0)).is_err());
    assert_eq!(fake.posts(), 0);
}

#[test]
fn funded_cap_allows_a_batch_above_250_but_live_balance_and_stage_limits_still_gate() {
    let dir = TestDir::new();
    let ids: Vec<String> = (0..8).map(|i| format!("m{i}")).collect();
    let refs: Vec<&str> = ids.iter().map(String::as_str).collect();
    // Eight 35-credit stages: 280 fresh credits, $5.60, above the old 250 cap.
    let eight = spec(&dir, &refs);
    assert!(check_credit_cap(MAX_CREDITS).is_ok());
    assert!(check_credit_cap(MAX_CREDITS + 1).is_err());
    assert!(check_credit_cap(0).is_err());
    // The run's own credit and dollar ceilings still refuse before any request.
    for (credits, cap) in [(279, Some(10.0)), (280, Some(5.59))] {
        let fake = Fake::new(vec![]);
        assert!(matches!(
            run(&fake, &eight, credits, cap),
            Err(Error::Budget(_))
        ));
        assert!(fake.sent.borrow().is_empty());
    }
    // Inside both ceilings, the live whole-batch balance gate is reached and refuses.
    let fake = Fake::new(vec![json!({"balance":279})]);
    assert!(run(&fake, &eight, MAX_CREDITS, Some(10.0)).is_err());
    assert_eq!(fake.sent.borrow().len(), 1);
    assert_eq!(fake.posts(), 0);
    // The 32-stage limit and 250-credit stage valuation are unchanged.
    let ids: Vec<String> = (0..MAX_STAGES + 1).map(|i| format!("s{i}")).collect();
    let refs: Vec<&str> = ids.iter().map(String::as_str).collect();
    let fake = Fake::new(vec![]);
    assert!(run(&fake, &spec(&dir, &refs), MAX_CREDITS, Some(40.0)).is_err());
    assert!(fake.sent.borrow().is_empty());
    assert_eq!(MAX_STAGES, 32);
    assert_eq!(MAX_STAGE_CREDITS, 250);
}

#[test]
fn each_paid_stage_rechecks_balance_and_completed_models_resume_free() {
    let dir = TestDir::new();
    let spec = spec(&dir, &["a", "b"]);
    let mut fake = Fake::new(vec![
        json!({"balance":100}),
        json!({"balance":100}),
        json!({"id":"task-a"}),
        json!({"id":"task-a","type":"image-to-3d","status":"IN_PROGRESS"}),
        completed("task-a"),
        json!({"balance":34}),
    ]);
    fake.ledger = Some(dir.0.clone());
    assert!(run(&fake, &spec, 150, Some(3.0)).is_err());
    assert_eq!(fake.posts(), 1);
    assert!(dir.0.join("a-0.glb").is_file());
    let next = Fake::new(vec![
        json!({"balance":35}),
        json!({"balance":35}),
        json!({"id":"task-b"}),
        completed("task-b"),
    ]);
    run(&next, &spec, 35, Some(0.7)).unwrap();
    assert_eq!(next.posts(), 1);
    run(&Fake::new(vec![]), &spec, 1, Some(0.01)).unwrap();
    std::fs::remove_file(dir.0.join("a-0.glb")).unwrap();
    assert!(run(&Fake::new(vec![]), &spec, 35, Some(1.0)).is_err());
}

#[test]
fn uncertain_submission_is_held_and_never_retried_automatically() {
    let dir = TestDir::new();
    let spec = super::tests::spec(&dir, &["a"]);
    let fake = Fake::new(vec![
        json!({"balance":100}),
        json!({"balance":100}),
        json!({"unexpected":true}),
    ]);
    assert!(run(&fake, &spec, 35, Some(1.0)).is_err());
    assert_eq!(fake.posts(), 1);
    assert_eq!(pending_credits(&Ledger::open(&dir.0).unwrap()).unwrap(), 35);
    assert!(run(&Fake::new(vec![]), &spec, 35, Some(1.0)).is_err());
    let mut ledger = Ledger::open(&dir.0).unwrap();
    ledger.recover("a", "task-a").unwrap();
    drop(ledger);
    let resumed = Fake::new(vec![completed("task-a")]);
    run(&resumed, &spec, 1, Some(0.01)).unwrap();
    assert_eq!(resumed.posts(), 0);
}

#[test]
fn pending_holds_reduce_usable_balance_and_bad_reservations_refuse() {
    let dir = TestDir::new();
    let mut ledger = Ledger::open(&dir.0).unwrap();
    let (identity, credits) = spec(&dir, &["held"]).jobs[0].priced().unwrap();
    ledger
        .record(
            "held",
            Event::Reserved {
                identity,
                estimated_usd: credits as f64 * USD_PER_CREDIT,
            },
        )
        .unwrap();
    let checked = check(
        &Fake::new(vec![json!({"balance":40})]),
        "key",
        6,
        Some(&ledger),
    )
    .unwrap();
    assert!(!checked.sufficient);
    assert_eq!(checked.pending_local_credits, 35);
    assert!(
        !check(
            &Fake::new(vec![json!({"balance":u64::MAX})]),
            "key",
            u64::MAX,
            Some(&ledger)
        )
        .unwrap()
        .sufficient
    );
    let identity = Identity {
        model: "meshy/rigging".into(),
        request: json!({"credits":5}),
    };
    ledger
        .record(
            "bad",
            Event::Reserved {
                identity,
                estimated_usd: 1.0,
            },
        )
        .unwrap();
    assert!(pending_credits(&ledger).is_err());
}

#[test]
fn task_status_failure_mismatch_and_timeout_preserve_reservations() {
    for status in [
        "FAILED", "EXPIRED", "CANCELED", "UNKNOWN", "MISMATCH", "TIMEOUT",
    ] {
        let dir = TestDir::new();
        let spec = super::tests::spec(&dir, &["a"]);
        let mut values = vec![
            json!({"balance":100}),
            json!({"balance":100}),
            json!({"id":"task-a"}),
        ];
        if status == "TIMEOUT" {
            values.extend(
                (0..240).map(|_| json!({"id":"task-a","type":"image-to-3d","status":"PENDING"})),
            );
        } else {
            values.push(
                json!({"id":if status=="MISMATCH" {"other"} else {"task-a"},"type":"image-to-3d","status":status}),
            );
        }
        let fake = Fake::new(values);
        assert!(run(&fake, &spec, 35, Some(1.0)).is_err());
        assert_eq!(fake.posts(), 1);
        assert_eq!(pending_credits(&Ledger::open(&dir.0).unwrap()).unwrap(), 35);
    }
}

#[test]
fn changed_identity_and_invalid_download_are_never_paid_again() {
    let dir = TestDir::new();
    let mut spec = spec(&dir, &["a"]);
    let mut fake = Fake::new(vec![
        json!({"balance":100}),
        json!({"balance":100}),
        json!({"id":"task-a"}),
        completed("task-a"),
    ]);
    fake.bytes = b"bad".to_vec();
    assert!(run(&fake, &spec, 35, Some(1.0)).is_err());
    assert_eq!(pending_credits(&Ledger::open(&dir.0).unwrap()).unwrap(), 0);
    let resumed = Fake::new(vec![]);
    run(&resumed, &spec, 1, Some(0.01)).unwrap();
    assert_eq!(resumed.posts(), 0);
    spec.jobs[0].stage = JobStage::Rig {
        input_task_id: "task-a".into(),
        height_meters: 1.8,
    };
    assert!(run(&Fake::new(vec![]), &spec, 5, Some(1.0)).is_err());
}

#[test]
fn rig_downloads_only_documented_outputs_and_rejects_foreign_urls() {
    let dir = TestDir::new();
    let spec = Spec {
        out_dir: dir.0.clone(),
        external_hold: dir.0.join("hold.json"),
        jobs: vec![JobSpec {
            id: "rig".into(),
            stage: JobStage::Rig {
                input_task_id: "task-a".into(),
                height_meters: 1.8,
            },
        }],
    };
    let fake = Fake::new(vec![
        json!({"balance":5}),
        json!({"balance":5}),
        json!({"id":"rig-a"}),
        json!({"id":"rig-a","type":"rig","status":"SUCCEEDED","consumed_credits":5,"output":{
        "rigged_character_glb_url":"https://assets.meshy.ai/rig.glb", "basic_animations":{"walking_glb_url":"https://assets.meshy.ai/walk.glb","running_glb_url":"https://assets.meshy.ai/run.glb"}}}),
    ]);
    run(&fake, &spec, 5, Some(0.1)).unwrap();
    assert_eq!(fake.downloads.borrow().len(), 3);
    let sent = fake.sent.borrow();
    assert_eq!(sent[2].url, "https://api.meshy.ai/openapi/v2/rigging");
    let params: Value = serde_json::from_str(sent[2].body.as_ref().unwrap()).unwrap();
    assert_eq!(params["skeleton_template"], "meshyrig");
    assert_eq!(sent[3].url, "https://api.meshy.ai/openapi/v2/tasks/rig-a");
    assert!(output_urls("meshy/image-to-3d", &json!({})).is_err());
    assert!(output_urls(
        "meshy/image-to-3d",
        &json!({"output":{"model_urls":{"glb":"https://evil/model.glb"}}})
    )
    .is_err());
    for value in [
        glb(json!({"asset":{"version":"1.0"}})),
        glb(json!({"asset":{"version":"2.0"},"buffers":[{"uri":"https://evil/x"}]})),
        glb(json!({"asset":{"version":"2.0"},"images":{}})),
        b"bad".to_vec(),
    ] {
        assert!(validate_glb(&value).is_err());
    }
}

#[test]
fn consumption_receipts_survive_reopen_and_price_drift_stops_next_stage() {
    let dir = TestDir::new();
    let spec = spec(&dir, &["a", "b"]);
    let mut result = completed("task-a");
    result["consumed_credits"] = json!(40);
    let fake = Fake::new(vec![
        json!({"balance":100}),
        json!({"balance":100}),
        json!({"id":"task-a"}),
        result,
    ]);
    assert!(matches!(
        run(&fake, &spec, 150, Some(3.0)),
        Err(Error::Budget(_))
    ));
    assert_eq!(fake.posts(), 1);
    assert!(dir.0.join("a-0.glb").is_file());
    let mut ledger = Ledger::open(&dir.0).unwrap();
    assert_eq!(ledger.job("a").unwrap().consumed_credits, Some(40));
    assert!(matches!(pending_credits(&ledger), Err(Error::Budget(_))));
    assert!(ledger
        .record(
            "a",
            Event::Usage {
                consumed_credits: 40
            }
        )
        .is_err());
    drop(ledger);
    let dir = TestDir::new();
    let spec = super::tests::spec(&dir, &["a"]);
    let mut result = completed("task-a");
    result["consumed_credits"] = json!(-1);
    let fake = Fake::new(vec![
        json!({"balance":100}),
        json!({"balance":100}),
        json!({"id":"task-a"}),
        result,
    ]);
    assert!(run(&fake, &spec, 35, Some(1.0)).is_err());
    assert_eq!(fake.posts(), 1);
}

#[test]
fn v1_submitted_stages_resume_on_the_shared_v2_route_without_creating() {
    for model in ["meshy-7.1", "meshy-t2"] {
        let dir = TestDir::new();
        let spec = parse_spec(&json!({"out_dir":dir.0, "jobs":[{"id":"legacy","kind":"image","ai_model":model,
            "image_url":"https://example.com/bicycle.png","geometry_resolution":"standard","texture_resolution":"2k",
            "target_polycount":4500,"pose_mode":""}]}).to_string()).unwrap();
        let mut params = json!({"image_url":"https://example.com/bicycle.png","ai_model":model,
            "model_type":"standard","geometry_resolution":"standard","texture_resolution":"2k",
            "should_texture":true,"enable_pbr":true,"should_remesh":true,"topology":"triangle",
            "target_polycount":4500,"pose_mode":"","image_enhancement":false,"target_formats":["glb"]});
        let credits = if model == "meshy-t2" {
            params["model_type"] = json!("smart-topology");
            for key in [
                "geometry_resolution",
                "should_remesh",
                "topology",
                "image_enhancement",
            ] {
                params.as_object_mut().unwrap().remove(key);
            }
            15
        } else {
            30
        };
        let mut ledger = Ledger::open(&dir.0).unwrap();
        ledger.record("legacy", Event::Reserved {
            estimated_usd: credits as f64 / 50.0,
            identity: Identity {model:"meshy/image-to-3d".into(),
                request:json!({"credits":credits,"usd_per_credit":0.02,"pricing_checked":"2026-10-03","params":params})},
        }).unwrap();
        ledger
            .record(
                "legacy",
                Event::Submitted {
                    status_url: "https://api.meshy.ai/openapi/v1/image-to-3d/old-id".into(),
                },
            )
            .unwrap();
        drop(ledger);
        let mut finished = completed("old-id");
        finished["consumed_credits"] = json!(credits);
        let fake = Fake::new(vec![finished]);
        run(&fake, &spec, 1, Some(0.02)).unwrap();
        assert_eq!(fake.posts(), 0);
        assert_eq!(
            fake.sent.borrow()[0].url,
            "https://api.meshy.ai/openapi/v2/tasks/old-id"
        );
        assert!(dir.0.join("legacy-0.glb").is_file());
    }
}

#[test]
fn poll_honors_retry_after_and_waits_for_a_confirmed_charge() {
    let dir = TestDir::new();
    let spec = spec(&dir, &["one"]);
    let mut missing_charge = completed("job");
    missing_charge["consumed_credits"] = Value::Null;
    let fake = Fake::new(vec![
        json!({"balance":35}),
        json!({"balance":35}),
        json!({"id":"job","status":"PENDING","type":"image-to-3d"}),
        Value::Null,
        json!({"id":"job","type":"image-to-3d","status":"IN_PROGRESS"}),
        missing_charge,
        completed("job"),
    ]);
    {
        let mut replies = fake.replies.borrow_mut();
        replies[2].as_mut().unwrap().retry_after_seconds = Some(2);
        replies[3].as_mut().unwrap().status = 429;
        replies[3].as_mut().unwrap().retry_after_seconds = Some(7);
        replies[4].as_mut().unwrap().retry_after_seconds = Some(3);
    }
    let mut delays = vec![];
    generate(
        &fake,
        "key",
        &spec,
        35,
        Some(0.70),
        &mut Vec::new(),
        &mut |d| delays.push(d.as_secs()),
    )
    .unwrap();
    assert_eq!(delays, [2, 7, 3, 5]);
    assert_eq!(fake.posts(), 1);
    let sent = fake.sent.borrow();
    assert_eq!(sent[0].url, "https://api.meshy.ai/openapi/v2/balance");
    assert_eq!(sent[2].url, "https://api.meshy.ai/openapi/v2/image-to-3d");
    assert!(sent[3..]
        .iter()
        .all(|r| r.url == "https://api.meshy.ai/openapi/v2/tasks/job"));
    let params: Value = serde_json::from_str(sent[2].body.as_ref().unwrap()).unwrap();
    assert_eq!(params["texture_model"], "meshy-7");
    assert!(params.get("model_type").is_none());
    assert_eq!(
        Ledger::open(&dir.0)
            .unwrap()
            .job("one")
            .unwrap()
            .consumed_credits,
        Some(35)
    );
}

#[test]
fn long_poll_hint_or_wrong_task_type_retains_the_same_reservation() {
    let dir = TestDir::new();
    let spec = spec(&dir, &["probe"]);
    let fake = Fake::new(vec![
        json!({"balance":35}),
        json!({"balance":35}),
        json!({"id":"probe-id"}),
    ]);
    fake.replies.borrow_mut()[2]
        .as_mut()
        .unwrap()
        .retry_after_seconds = Some(u64::MAX);
    assert!(run(&fake, &spec, 35, Some(0.70)).is_err());
    assert_eq!(fake.posts(), 1);
    let mut wrong = completed("probe-id");
    wrong["type"] = json!("rig");
    let retry = Fake::new(vec![wrong]);
    assert!(run(&retry, &spec, 1, Some(0.02)).is_err());
    assert_eq!(retry.posts(), 0);
    assert_eq!(pending_credits(&Ledger::open(&dir.0).unwrap()).unwrap(), 35);
}

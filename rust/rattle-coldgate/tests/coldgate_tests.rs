use rattle_coldgate::{
    consume_approval, digest_eq, evaluate_mcp_airlock, evaluate_release_gate, evaluate_witnesses,
    ApprovalToken, CheckStatus, Digest32, GateVerdict, McpDecision, McpMethod, ToolAnnotation,
    WitnessEntry, MAX_CHECKS, MAX_REVIEW_ROUNDS, MAX_TOKEN_AGE_SECS, ZERO_DIGEST,
};

fn make_digest(seed: u8) -> Digest32 {
    let mut d = [0u8; 32];
    for (idx, b) in d.iter_mut().enumerate() {
        *b = seed.wrapping_add((idx as u8).wrapping_mul(7));
    }
    d
}

fn valid_witness(check_seed: u8, tree_digest: Digest32) -> WitnessEntry {
    WitnessEntry {
        check_id_hash: make_digest(check_seed),
        tree_digest,
        status: CheckStatus::Verified,
        firsthand: true,
        has_failed_before_on_digest: false,
    }
}

fn valid_token(tree_digest: Digest32, issued_at_s: u64) -> ApprovalToken {
    ApprovalToken {
        tree_digest,
        approver_id_hash: make_digest(99),
        issued_at_s,
        expires_at_s: issued_at_s + MAX_TOKEN_AGE_SECS,
        consumed: false,
    }
}

#[test]
fn digest_eq_constant_time_behavior() {
    let a = make_digest(11);
    let b = make_digest(11);
    assert!(digest_eq(&a, &b));
    for idx in 0..32 {
        let mut flipped = b;
        flipped[idx] ^= 0x01;
        assert!(!digest_eq(&a, &flipped));
    }
    assert!(digest_eq(&ZERO_DIGEST, &[0u8; 32]));
}

#[test]
fn witness_evaluation_covers_bounds_duplicates_staleness_and_flakes() {
    let tree = make_digest(42);
    let w1 = valid_witness(1, tree);
    let w2 = valid_witness(2, tree);

    assert_eq!(
        evaluate_witnesses(&tree, 0, &[w1]),
        GateVerdict::DenyMissingWitness
    );
    assert_eq!(
        evaluate_witnesses(&tree, MAX_CHECKS + 1, &[w1]),
        GateVerdict::DenyMissingWitness
    );
    assert_eq!(
        evaluate_witnesses(&tree, 2, &[w1]),
        GateVerdict::DenyMissingWitness
    );

    // Duplicate check_id_hash must fail even when entries.len() == required_count
    assert_eq!(
        evaluate_witnesses(&tree, 2, &[w1, w1]),
        GateVerdict::DenyDuplicateCheckId
    );

    // Non-firsthand rejected
    let mut secondhand = w2;
    secondhand.firsthand = false;
    assert_eq!(
        evaluate_witnesses(&tree, 2, &[w1, secondhand]),
        GateVerdict::DenyUnattested
    );

    // Stale digest rejected
    let mut stale = w2;
    stale.tree_digest = make_digest(43);
    assert_eq!(
        evaluate_witnesses(&tree, 2, &[w1, stale]),
        GateVerdict::DenyStaleDigest
    );

    // Flake anti-laundering: Verified latest status still fails if has_failed_before_on_digest
    let mut laundered = w2;
    laundered.has_failed_before_on_digest = true;
    laundered.status = CheckStatus::Verified;
    assert_eq!(
        evaluate_witnesses(&tree, 2, &[w1, laundered]),
        GateVerdict::DenyFlakeDetected
    );

    // Explicit Failed / NotRun / Unknown
    let mut failed = w2;
    failed.status = CheckStatus::Failed;
    assert_eq!(
        evaluate_witnesses(&tree, 2, &[w1, failed]),
        GateVerdict::DenyFailedCheck
    );

    let mut not_run = w2;
    not_run.status = CheckStatus::NotRun;
    assert_eq!(
        evaluate_witnesses(&tree, 2, &[w1, not_run]),
        GateVerdict::DenyMissingWitness
    );

    let mut unknown = w2;
    unknown.status = CheckStatus::Unknown;
    assert_eq!(
        evaluate_witnesses(&tree, 2, &[w1, unknown]),
        GateVerdict::DenyUnattested
    );

    // Unrequired failing check alongside required passing check still denies
    assert_eq!(
        evaluate_witnesses(&tree, 1, &[w1, failed]),
        GateVerdict::DenyFailedCheck
    );

    // Passing case
    assert_eq!(
        evaluate_witnesses(&tree, 2, &[w1, w2]),
        GateVerdict::Allow
    );
}

#[test]
fn release_gate_enforces_cross_family_rounds_and_token() {
    let tree = make_digest(77);
    let witnesses = [valid_witness(1, tree), valid_witness(2, tree)];
    let now = 1_700_000_500;
    let token = valid_token(tree, 1_700_000_000);

    // Valid cross-family release
    assert_eq!(
        evaluate_release_gate(&tree, 2, &witnesses, 1, 2, &[3, 4], 1, &token, now),
        GateVerdict::Allow
    );
    assert_eq!(
        evaluate_release_gate(&tree, 2, &witnesses, 1, 2, &[3, 4], MAX_REVIEW_ROUNDS, &token, now),
        GateVerdict::Allow
    );

    // Reviewer same as author or contributor
    assert_eq!(
        evaluate_release_gate(&tree, 2, &witnesses, 1, 1, &[3, 4], 1, &token, now),
        GateVerdict::DenySameFamilyReviewer
    );
    assert_eq!(
        evaluate_release_gate(&tree, 2, &witnesses, 1, 4, &[3, 4], 1, &token, now),
        GateVerdict::DenySameFamilyReviewer
    );

    // Round out of 1..=3 bounds
    assert_eq!(
        evaluate_release_gate(&tree, 2, &witnesses, 1, 2, &[3], 0, &token, now),
        GateVerdict::DenyRoundExceeded
    );
    assert_eq!(
        evaluate_release_gate(&tree, 2, &witnesses, 1, 2, &[3], MAX_REVIEW_ROUNDS + 1, &token, now),
        GateVerdict::DenyRoundExceeded
    );

    // Zero approver hash
    let mut bad_approver = token;
    bad_approver.approver_id_hash = ZERO_DIGEST;
    assert_eq!(
        evaluate_release_gate(&tree, 2, &witnesses, 1, 2, &[3], 1, &bad_approver, now),
        GateVerdict::DenyApprovalMissingOrInvalid
    );

    // Wrong tree digest
    let mut wrong_tree = token;
    wrong_tree.tree_digest = make_digest(78);
    assert_eq!(
        evaluate_release_gate(&tree, 2, &witnesses, 1, 2, &[3], 1, &wrong_tree, now),
        GateVerdict::DenyApprovalMissingOrInvalid
    );

    // Expired or over-aged token
    assert_eq!(
        evaluate_release_gate(
            &tree,
            2,
            &witnesses,
            1,
            2,
            &[3],
            1,
            &token,
            token.expires_at_s + 1
        ),
        GateVerdict::DenyApprovalMissingOrInvalid
    );
    let mut over_aged = token;
    over_aged.expires_at_s = over_aged.issued_at_s + MAX_TOKEN_AGE_SECS + 1;
    assert_eq!(
        evaluate_release_gate(&tree, 2, &witnesses, 1, 2, &[3], 1, &over_aged, now),
        GateVerdict::DenyApprovalMissingOrInvalid
    );
    assert_eq!(
        evaluate_release_gate(
            &tree,
            2,
            &witnesses,
            1,
            2,
            &[3],
            1,
            &token,
            token.issued_at_s - 1
        ),
        GateVerdict::DenyApprovalMissingOrInvalid
    );
}

#[test]
fn approval_consumption_is_monotonic_and_single_use() {
    let tree = make_digest(55);
    let issued = 1_700_000_000;
    let tok = valid_token(tree, issued);

    let (ok1, consumed_tok) = consume_approval(tok, &tree, issued + 100);
    assert!(ok1);
    assert!(consumed_tok.consumed);

    // Re-consuming must fail and preserve consumed == true
    let (ok2, second_tok) = consume_approval(consumed_tok, &tree, issued + 101);
    assert!(!ok2);
    assert!(second_tok.consumed);

    // Consuming an expired token fails without flipping consumed
    let (ok3, unconsumed_tok) = consume_approval(tok, &tree, tok.expires_at_s + 1);
    assert!(!ok3);
    assert!(!unconsumed_tok.consumed);
}

#[test]
fn mcp_airlock_fails_closed_per_2026_07_28_rules() {
    let safe_ann = ToolAnnotation {
        has_read_only_hint: true,
        read_only_hint: true,
        has_destructive_hint: true,
        destructive_hint: false,
    };
    let omitted_ann = ToolAnnotation {
        has_read_only_hint: false,
        read_only_hint: true,
        has_destructive_hint: false,
        destructive_hint: false,
    };

    // Batch always rejected even for Initialize or safe ToolsCall
    assert_eq!(
        evaluate_mcp_airlock(true, McpMethod::Initialize, true, false, safe_ann),
        McpDecision::DenyBatchRejected
    );
    assert_eq!(
        evaluate_mcp_airlock(true, McpMethod::ToolsCall, true, false, safe_ann),
        McpDecision::DenyBatchRejected
    );

    // Unknown method rejected
    assert_eq!(
        evaluate_mcp_airlock(false, McpMethod::OtherUnknown, true, false, safe_ann),
        McpDecision::DenyUnknownMethod
    );

    // Control methods allowed regardless of tool allowlist/annotations
    for method in [
        McpMethod::Initialize,
        McpMethod::NotificationsInitialized,
        McpMethod::ToolsList,
    ] {
        assert_eq!(
            evaluate_mcp_airlock(false, method, false, true, omitted_ann),
            McpDecision::AllowMethod
        );
    }

    // ToolsCall checks order and fail-closed defaults
    assert_eq!(
        evaluate_mcp_airlock(false, McpMethod::ToolsCall, true, true, safe_ann),
        McpDecision::DenyHardDenyPattern
    );
    assert_eq!(
        evaluate_mcp_airlock(false, McpMethod::ToolsCall, false, false, safe_ann),
        McpDecision::DenyNotAllowlisted
    );
    assert_eq!(
        evaluate_mcp_airlock(false, McpMethod::ToolsCall, true, false, omitted_ann),
        McpDecision::DenyMissingReadOnlyHint
    );
    assert_eq!(
        evaluate_mcp_airlock(
            false,
            McpMethod::ToolsCall,
            true,
            false,
            ToolAnnotation {
                has_read_only_hint: true,
                read_only_hint: false,
                has_destructive_hint: true,
                destructive_hint: false,
            }
        ),
        McpDecision::DenyMissingReadOnlyHint
    );
    assert_eq!(
        evaluate_mcp_airlock(
            false,
            McpMethod::ToolsCall,
            true,
            false,
            ToolAnnotation {
                has_read_only_hint: true,
                read_only_hint: true,
                has_destructive_hint: false,
                destructive_hint: false,
            }
        ),
        McpDecision::DenyDestructiveHint
    );
    assert_eq!(
        evaluate_mcp_airlock(
            false,
            McpMethod::ToolsCall,
            true,
            false,
            ToolAnnotation {
                has_read_only_hint: true,
                read_only_hint: true,
                has_destructive_hint: true,
                destructive_hint: true,
            }
        ),
        McpDecision::DenyDestructiveHint
    );
    assert_eq!(
        evaluate_mcp_airlock(false, McpMethod::ToolsCall, true, false, safe_ann),
        McpDecision::AllowReadOnlyTool
    );
}

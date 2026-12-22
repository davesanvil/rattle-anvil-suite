//! 1:1 executable Rust mirror of `crates/rattle-coldgate/src/lib.rt`.
//! Zero external dependencies, zero panics, constant-time 32-byte digest comparison,
//! witness/release gate, monotonic approval token consumption, and fail-closed MCP airlock.

pub const MAX_CHECKS: usize = 16;
pub const MAX_REVIEW_ROUNDS: u32 = 3;
pub const MAX_TOKEN_AGE_SECS: u64 = 3_600;

pub type Digest32 = [u8; 32];

pub const ZERO_DIGEST: Digest32 = [0u8; 32];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckStatus {
    Verified,
    Failed,
    StaleDigest,
    FlakeDetected,
    NotRun,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WitnessEntry {
    pub check_id_hash: Digest32,
    pub tree_digest: Digest32,
    pub status: CheckStatus,
    pub firsthand: bool,
    pub has_failed_before_on_digest: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ApprovalToken {
    pub tree_digest: Digest32,
    pub approver_id_hash: Digest32,
    pub issued_at_s: u64,
    pub expires_at_s: u64,
    pub consumed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GateVerdict {
    Allow,
    DenyMissingWitness,
    DenyDuplicateCheckId,
    DenyFailedCheck,
    DenyStaleDigest,
    DenyFlakeDetected,
    DenyUnattested,
    DenySameFamilyReviewer,
    DenyRoundExceeded,
    DenyApprovalMissingOrInvalid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum McpMethod {
    Initialize,
    NotificationsInitialized,
    ToolsList,
    ToolsCall,
    OtherUnknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum McpDecision {
    AllowMethod,
    AllowReadOnlyTool,
    DenyUnknownMethod,
    DenyBatchRejected,
    DenyNotAllowlisted,
    DenyHardDenyPattern,
    DenyMissingReadOnlyHint,
    DenyDestructiveHint,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ToolAnnotation {
    pub has_read_only_hint: bool,
    pub read_only_hint: bool,
    pub has_destructive_hint: bool,
    pub destructive_hint: bool,
}

/// Constant-time 32-byte digest comparison (total XOR fold).
#[inline(never)]
pub fn digest_eq(a: &Digest32, b: &Digest32) -> bool {
    let mut acc: u8 = 0;
    let mut i: usize = 0;
    while i < 32 {
        acc |= a[i] ^ b[i];
        i += 1;
    }
    acc == 0
}

/// Evaluates first-hand witness entries against `expected_digest`.
pub fn evaluate_witnesses(
    expected_digest: &Digest32,
    required_count: usize,
    entries: &[WitnessEntry],
) -> GateVerdict {
    if required_count == 0 || required_count > MAX_CHECKS || entries.len() < required_count {
        return GateVerdict::DenyMissingWitness;
    }

    let n = entries.len();
    let mut i: usize = 0;
    while i < n {
        let mut j: usize = i + 1;
        while j < n {
            if digest_eq(&entries[i].check_id_hash, &entries[j].check_id_hash) {
                return GateVerdict::DenyDuplicateCheckId;
            }
            j += 1;
        }
        i += 1;
    }

    let mut k: usize = 0;
    while k < n {
        let entry = entries[k];
        if !entry.firsthand {
            return GateVerdict::DenyUnattested;
        }
        if !digest_eq(&entry.tree_digest, expected_digest)
            || matches!(entry.status, CheckStatus::StaleDigest)
        {
            return GateVerdict::DenyStaleDigest;
        }
        if entry.has_failed_before_on_digest
            || matches!(entry.status, CheckStatus::FlakeDetected)
        {
            return GateVerdict::DenyFlakeDetected;
        }
        match entry.status {
            CheckStatus::Verified => {}
            CheckStatus::Failed => return GateVerdict::DenyFailedCheck,
            CheckStatus::NotRun => return GateVerdict::DenyMissingWitness,
            CheckStatus::Unknown => return GateVerdict::DenyUnattested,
            CheckStatus::StaleDigest => return GateVerdict::DenyStaleDigest,
            CheckStatus::FlakeDetected => return GateVerdict::DenyFlakeDetected,
        }
        k += 1;
    }

    GateVerdict::Allow
}

fn token_is_valid(
    token: &ApprovalToken,
    expected_digest: &Digest32,
    now_s: u64,
) -> bool {
    if digest_eq(&token.approver_id_hash, &ZERO_DIGEST) {
        return false;
    }
    if !digest_eq(&token.tree_digest, expected_digest) {
        return false;
    }
    if token.consumed {
        return false;
    }
    if token.expires_at_s <= token.issued_at_s {
        return false;
    }
    if token.expires_at_s - token.issued_at_s > MAX_TOKEN_AGE_SECS {
        return false;
    }
    if now_s < token.issued_at_s || now_s > token.expires_at_s {
        return false;
    }
    if now_s - token.issued_at_s > MAX_TOKEN_AGE_SECS {
        return false;
    }
    true
}

/// Combined release gate enforcing witnesses, cross-family reviewer independence,
/// review round ceiling (`1..=3`), and digest-bound approval token validity.
#[allow(clippy::too_many_arguments)]
pub fn evaluate_release_gate(
    expected_digest: &Digest32,
    required_count: usize,
    entries: &[WitnessEntry],
    author_family_id: u64,
    reviewer_family_id: u64,
    contributor_families: &[u64],
    round: u32,
    token: &ApprovalToken,
    now_s: u64,
) -> GateVerdict {
    let witness_verdict = evaluate_witnesses(expected_digest, required_count, entries);
    if !matches!(witness_verdict, GateVerdict::Allow) {
        return witness_verdict;
    }

    if reviewer_family_id == author_family_id {
        return GateVerdict::DenySameFamilyReviewer;
    }
    let mut i: usize = 0;
    while i < contributor_families.len() {
        if contributor_families[i] == reviewer_family_id {
            return GateVerdict::DenySameFamilyReviewer;
        }
        i += 1;
    }

    if !(1..=MAX_REVIEW_ROUNDS).contains(&round) {
        return GateVerdict::DenyRoundExceeded;
    }

    if !token_is_valid(token, expected_digest, now_s) {
        return GateVerdict::DenyApprovalMissingOrInvalid;
    }

    GateVerdict::Allow
}

/// Monotonic approval token consumption: transitions `consumed: false -> true`
/// only when all digest, identity, and age/expiry invariants hold.
pub fn consume_approval(
    token: ApprovalToken,
    expected_digest: &Digest32,
    now_s: u64,
) -> (bool, ApprovalToken) {
    if !token_is_valid(&token, expected_digest, now_s) {
        return (false, token);
    }
    let updated = ApprovalToken {
        tree_digest: token.tree_digest,
        approver_id_hash: token.approver_id_hash,
        issued_at_s: token.issued_at_s,
        expires_at_s: token.expires_at_s,
        consumed: true,
    };
    (true, updated)
}

/// Fail-closed MCP 2026-07-28 airlock policy evaluator.
pub fn evaluate_mcp_airlock(
    is_batch: bool,
    method: McpMethod,
    tool_in_allowlist: bool,
    hard_deny_matched: bool,
    ann: ToolAnnotation,
) -> McpDecision {
    if is_batch {
        return McpDecision::DenyBatchRejected;
    }

    match method {
        McpMethod::OtherUnknown => McpDecision::DenyUnknownMethod,
        McpMethod::Initialize
        | McpMethod::NotificationsInitialized
        | McpMethod::ToolsList => McpDecision::AllowMethod,
        McpMethod::ToolsCall => {
            if hard_deny_matched {
                McpDecision::DenyHardDenyPattern
            } else if !tool_in_allowlist {
                McpDecision::DenyNotAllowlisted
            } else if !(ann.has_read_only_hint && ann.read_only_hint) {
                McpDecision::DenyMissingReadOnlyHint
            } else if !(ann.has_destructive_hint && !ann.destructive_hint) {
                McpDecision::DenyDestructiveHint
            } else {
                McpDecision::AllowReadOnlyTool
            }
        }
    }
}

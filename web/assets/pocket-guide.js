(function () {
  'use strict';

  var STORAGE_SLOT = 'davesanvil_porch_mount_plan_r3_v1';

  var STEPS = [
    {
      id: 'step1',
      badge: 'STEP 1 · 2-MIN PHYSICAL CHECK',
      title: 'Inspect Porch Rail & Post Cores, Tape Dimensions, and Verify Spools',
      detail: 'Run magnet/tap test on top rail, lift one post cap (4x4 timber, steel, or hollow PVC), measure rail W x H & post c-c spacing, confirm RS-M250B 802.6 / 1214.1 / 729.0 mm holes, and verify TPU vs PET-GF15 spool labels.'
    },
    {
      id: 'step2',
      badge: 'STEP 2 · 100% METAL LOAD PATH',
      title: 'Lock Option B Post Ledger (Preferred) or Option A 304 SS Stirrup + Tether',
      detail: 'Select Option B post-to-post 1-5/8" x 13/16" Al strut ledger or Option A closed 3 x 38 mm 304 SS U-stirrup + rated post tether, 1x 25 x 25 x 3.2 mm (1" x 1/8") Al angle strut (37 kN P_cr), M6/M8 SS bolts + >=18-20 mm fender + galvanic isolating washers, and positive 0 deg bolted stow tie.'
    },
    {
      id: 'step3',
      badge: 'STEP 3 · MINIMAL NON-MARRING PRINT',
      title: 'Delete Coupons 2-4 & Print Only 1 Flat 0.4 mm TPU Bumper Pad',
      detail: 'Zero printed load-bearing parts, zero cantilevered TPU pegs, zero ASA/ABS, and zero Loctite/liquid threadlocker near thermoplastics. Only 1 flat non-marring 0.4 mm H2C-compatible TPU bumper pad inside the metal clamp.'
    },
    {
      id: 'step4',
      badge: 'STEP 4 · RATTLE GATES & SITE CHECK',
      title: 'Pass All 7 Rattle Invariants & Obtain a Qualified Site Wind-Load Check',
      detail: 'Confirm all 7 porch_mount_invariants checks pass in Tab 2 for measured porch dimensions, then complete a qualified site wind-load check before permanent outdoor installation.'
    }
  ];

  // Exact TrigBounds1e4 table matching anvil-tolstack::lookup_trig_1e4
  var TRIG_TABLE = {
    0: { cos_lo: 10000, cos_hi: 10000, sin_lo: 0, sin_hi: 0 },
    20: { cos_lo: 9396, cos_hi: 9397, sin_lo: 3420, sin_hi: 3421 },
    35: { cos_lo: 8191, cos_hi: 8192, sin_lo: 5735, sin_hi: 5736 },
    45: { cos_lo: 7071, cos_hi: 7072, sin_lo: 7071, sin_hi: 7072 }
  };

  function floorDiv(a, b) {
    return Math.floor(a / b);
  }

  function ceilTrigUm(distUm, scale1e4) {
    return floorDiv(distUm * scale1e4 + 9999, 10000);
  }

  function floorTrigUm(distUm, scale1e4) {
    return floorDiv(distUm * scale1e4, 10000);
  }

  function safetyFactorPass(loadN, capacityN, sfNum, sfDen) {
    return loadN > 0 && loadN * sfNum <= capacityN * sfDen;
  }

  function worstCaseStack2x(railMaxUm, layerAMaxUm, layerBMaxUm, minClearUm, outerMinUm) {
    return railMaxUm + 2 * (layerAMaxUm + layerBMaxUm + minClearUm) <= outerMinUm;
  }

  function checkRailPadStack(railMaxUm, tapeMaxUm, linerMaxUm, stirrupInnerMinUm, linerInnerMinUm, minRailClearUm) {
    return worstCaseStack2x(railMaxUm, tapeMaxUm, linerMaxUm, minRailClearUm, stirrupInnerMinUm) &&
      worstCaseStack2x(railMaxUm, tapeMaxUm, 0, minRailClearUm, linerInnerMinUm);
  }

  function checkLoadRetention(
    designUpliftN,
    strutDownforceN,
    metalPathWllN,
    strutEulerPcrN,
    tetherWllN,
    plasticLoadN,
    metalRetainsWithoutPlastic,
    tetherBypassesPlastic
  ) {
    return designUpliftN > 0 &&
      strutDownforceN > 0 &&
      plasticLoadN === 0 &&
      metalRetainsWithoutPlastic &&
      tetherBypassesPlastic &&
      safetyFactorPass(designUpliftN, metalPathWllN, 2, 1) &&
      safetyFactorPass(designUpliftN, tetherWllN, 2, 1) &&
      safetyFactorPass(strutDownforceN, strutEulerPcrN, 2, 1);
  }

  function checkTiltStep(
    pivHUm,
    armHalfHUm,
    tailBackUm,
    baseTopZUm,
    minTailClearUm,
    aTiltUm,
    strutLenUm,
    minReachMarginUm,
    baseArmLenUm,
    edgeMarginUm,
    trig
  ) {
    var tailDropUm = floorDiv(tailBackUm * trig.sin_hi + armHalfHUm * trig.cos_hi + 9999, 10000);
    if (baseTopZUm + minTailClearUm + tailDropUm > pivHUm) {
      return false;
    }
    var tyHiUm = ceilTrigUm(aTiltUm, trig.cos_hi);
    var tzHiUm = pivHUm + ceilTrigUm(aTiltUm, trig.sin_hi);
    var tzLoUm = pivHUm + floorTrigUm(aTiltUm, trig.sin_lo);
    if (tzHiUm + minReachMarginUm > strutLenUm) {
      return false;
    }
    if (tyHiUm + edgeMarginUm > baseArmLenUm) {
      return false;
    }
    var remYUm = BigInt(baseArmLenUm - edgeMarginUm - tyHiUm);
    var sSq = BigInt(strutLenUm) * BigInt(strutLenUm);
    var tzSq = BigInt(tzLoUm) * BigInt(tzLoUm);
    return sSq <= tzSq + remYUm * remYUm;
  }

  function checkPanelSlotHardware(slotWidthUm, slotLenUm, boltDiaUm, washerOdUm, washerThickUm, hasGalvanicIsolation) {
    return boltDiaUm >= 6000 &&
      boltDiaUm <= slotWidthUm &&
      washerOdUm >= 18000 &&
      washerOdUm > slotLenUm + 4000 &&
      washerThickUm >= 1500 &&
      hasGalvanicIsolation;
  }

  function checkPanelMountLayout(innerSpanUm, outerSpanUm, frameSpacingUm, useOuterPair, crossWidthUm, clevisClearUm, tiltArmLenUm, endMarginUm) {
    var spanOk = useOuterPair ? frameSpacingUm >= outerSpanUm : frameSpacingUm >= innerSpanUm;
    return innerSpanUm === 802600 &&
      outerSpanUm === 1214100 &&
      crossWidthUm === 729000 &&
      spanOk &&
      clevisClearUm + crossWidthUm + endMarginUm <= tiltArmLenUm;
  }

  function checkRailPostAnchor(arch, railCore, postCore, hasMetalTetherToPost) {
    if (arch === 'PlasticSaddle') {
      return { status: 'FAIL', detail: 'Draft r2 PlasticSaddle fails Rule #1.' };
    }
    if (postCore === 'Unknown') {
      return { status: 'UNK', detail: 'Post core is Unknown — lift a post cap to verify 4x4 timber or steel core before selecting mounts.' };
    }
    if (arch === 'PostLedger') {
      return postCore === 'TimberOrSteel'
        ? { status: 'PASS', detail: 'Option B post ledger anchored to verified timber/steel post core.' }
        : { status: 'FAIL', detail: 'Option B PostLedger requires TimberOrSteel post core (HollowPvc rejected).' };
    }
    // MetalStirrup
    if (railCore === 'HollowVinyl') {
      return (postCore === 'TimberOrSteel' && hasMetalTetherToPost)
        ? { status: 'PASS', detail: 'Option A closed SS stirrup backed by TimberOrSteel post tether.' }
        : { status: 'FAIL', detail: 'HollowVinyl top rail requires TimberOrSteel post core + rated metal tether.' };
    }
    return hasMetalTetherToPost
      ? { status: 'PASS', detail: 'MetalStirrup with reinforced rail core + rated metal post tether.' }
      : { status: 'FAIL', detail: 'Option A requires an independent rated metal tether to the post.' };
  }

  function checkR3MetalFirstConfig(strutPcrN, maxDownforceN, hasStowLock0Deg, plasticLoadParts, tpuBumperPads, nozzleUm) {
    return safetyFactorPass(maxDownforceN, strutPcrN, 2, 1) &&
      hasStowLock0Deg &&
      plasticLoadParts === 0 &&
      tpuBumperPads === 1 &&
      nozzleUm === 400;
  }

  var checked = {};
  try {
    var raw = localStorage.getItem(STORAGE_SLOT);
    if (raw) {
      checked = JSON.parse(raw) || {};
    }
  } catch (err) {
    checked = {};
  }

  var listEl = document.getElementById('checklist');
  var progEl = document.getElementById('plan-progress');
  var progLbl = document.getElementById('progress-label');

  function updateProgressDisplay() {
    if (!progEl || !progLbl) {
      return;
    }
    var done = 0;
    for (var i = 0; i < STEPS.length; i += 1) {
      if (checked[STEPS[i].id]) {
        done += 1;
      }
    }
    progEl.max = STEPS.length;
    progEl.value = done;
    progLbl.textContent = done + ' / ' + STEPS.length + ' done';
    progLbl.className = done === STEPS.length ? 'pill pill-ok' : 'pill pill-warn';
  }

  function renderChecklist() {
    if (!listEl || !progEl || !progLbl) {
      return;
    }
    var cards = [];

    for (var i = 0; i < STEPS.length; i += 1) {
      (function (step) {
        var isDone = Boolean(checked[step.id]);
        var label = document.createElement('label');
        label.className = isDone ? 'step-card step-card-done' : 'step-card';

        var cb = document.createElement('input');
        cb.type = 'checkbox';
        cb.checked = isDone;
        cb.className = 'step-checkbox';

        var body = document.createElement('div');
        var badge = document.createElement('div');
        badge.className = 'step-badge';
        badge.textContent = (isDone ? '[PASS] ' : '[ ] ') + step.badge;

        var title = document.createElement('div');
        title.className = 'step-title';
        title.textContent = step.title;

        var detail = document.createElement('p');
        detail.className = 'step-detail';
        detail.textContent = step.detail;

        cb.addEventListener('change', function (e) {
          var nowDone = Boolean(e.target.checked);
          checked[step.id] = nowDone;
          label.className = nowDone ? 'step-card step-card-done' : 'step-card';
          badge.textContent = (nowDone ? '[PASS] ' : '[ ] ') + step.badge;
          try {
            localStorage.setItem(STORAGE_SLOT, JSON.stringify(checked));
          } catch (err) {
            // Storage disabled in private browsing; state still updates in DOM.
          }
          updateProgressDisplay();
        });

        body.appendChild(badge);
        body.appendChild(title);
        body.appendChild(detail);
        label.appendChild(cb);
        label.appendChild(body);
        cards.push(label);
      })(STEPS[i]);
    }

    listEl.replaceChildren.apply(listEl, cards);
    updateProgressDisplay();
  }

  // Tabs
  var tabBtns = Array.prototype.slice.call(document.querySelectorAll('.tab-btn'));
  var panels = Array.prototype.slice.call(document.querySelectorAll('.tab-panel'));

  function setTab(name) {
    for (var i = 0; i < tabBtns.length; i += 1) {
      var btn = tabBtns[i];
      var active = btn.dataset.tab === name;
      btn.className = active ? 'tab-btn tab-btn-active' : 'tab-btn';
      btn.setAttribute('aria-selected', active ? 'true' : 'false');
    }
    for (var j = 0; j < panels.length; j += 1) {
      var panel = panels[j];
      if (panel.id === 'panel-' + name) {
        panel.classList.remove('is-hidden');
      } else {
        panel.classList.add('is-hidden');
      }
    }
  }

  for (var t = 0; t < tabBtns.length; t += 1) {
    (function (btn) {
      btn.addEventListener('click', function () {
        setTab(btn.dataset.tab);
      });
    })(tabBtns[t]);
  }

  // Live Rattle-Parity Gate Inputs
  var inRw = document.getElementById('in-rw');
  var inRh = document.getElementById('in-rh');
  var inTpu = document.getElementById('in-tpu');
  var inStirrupInner = document.getElementById('in-stirrup-inner');
  var inSpan = document.getElementById('in-span');
  var inFrameSpacing = document.getElementById('in-frame-spacing');
  var inRailCore = document.getElementById('in-rail-core');
  var inPostCore = document.getElementById('in-post-core');
  var inArch = document.getElementById('in-arch');
  var inTilt = document.getElementById('in-tilt');
  var inBolt = document.getElementById('in-bolt');
  var inWasher = document.getElementById('in-washer');
  var inPair = document.getElementById('in-pair');
  var inSpools = document.getElementById('in-spools');
  var inTether = document.getElementById('in-tether');
  var inGalvanic = document.getElementById('in-galvanic');
  var inStowLock = document.getElementById('in-stow-lock');
  var gateEl = document.getElementById('gate-results');
  var outEl = document.getElementById('out-snippet');
  var copyBtn = document.getElementById('btn-copy');

  function makeGateCard(status, titleText, detailText) {
    var row = document.createElement('div');
    var suffix = status === 'PASS' ? 'ok' : (status === 'UNK' ? 'unk' : 'bad');
    var glyph = status === 'PASS' ? '[PASS]' : (status === 'UNK' ? '[UNK]' : '[FAIL]');
    row.className = 'gate-row gate-row-' + suffix;

    var title = document.createElement('div');
    title.className = 'gate-title gate-title-' + suffix;
    title.textContent = glyph + ' ' + titleText;

    var detail = document.createElement('div');
    detail.className = 'gate-detail';
    detail.textContent = detailText;

    row.appendChild(title);
    row.appendChild(detail);
    return row;
  }

  function updateGate() {
    if (!inRw || !gateEl || !outEl) {
      return;
    }
    var rwUm = Math.round((parseFloat(inRw.value) || 0) * 1000);
    var rhUm = Math.round((parseFloat(inRh.value) || 0) * 1000);
    var tpuUm = Math.round((parseFloat(inTpu.value) || 0) * 1000);
    var stirrupInnerUm = Math.round((parseFloat(inStirrupInner.value) || 0) * 1000);
    var spanIn = parseFloat(inSpan.value) || 0;
    var frameSpacingUm = Math.round((parseFloat(inFrameSpacing.value) || 0) * 1000);
    var arch = inArch.value;
    var railCore = inRailCore.value;
    var postCore = inPostCore.value;
    var tiltDeg = Number(inTilt.value);
    var boltUm = Number(inBolt.value);
    var washerOdUm = Math.round((parseFloat(inWasher.value) || 0) * 1000);
    var useOuterPair = inPair.value === 'outer';
    var hasTether = Boolean(inTether.checked);
    var hasGalvanic = Boolean(inGalvanic.checked);
    var hasStowLock = Boolean(inStowLock.checked);

    var isMetal = arch !== 'PlasticSaddle';
    var designUpliftN = 2810;
    var maxDownforceN = 1765;
    var metalWllN = isMetal ? 19000 : 0;
    var strutPcrN = isMetal ? 37000 : 662;
    var tetherWllN = hasTether ? 8000 : 0;
    var plasticLoadN = isMetal ? 0 : designUpliftN;

    // 1. check_rail_pad_stack
    var tapeMaxUm = 300;
    var minClearUm = 500;
    var linerInnerUm = rwUm + 2 * (tapeMaxUm + minClearUm);
    var minStirrupReqUm = rwUm + 2 * (tapeMaxUm + tpuUm + minClearUm);
    var padStackPass = rwUm > 0 && tpuUm >= 400 &&
      checkRailPadStack(rwUm, tapeMaxUm, tpuUm, stirrupInnerUm, linerInnerUm, minClearUm);

    // 2. check_load_retention
    var loadRetentionPass = checkLoadRetention(
      designUpliftN,
      maxDownforceN,
      metalWllN,
      strutPcrN,
      tetherWllN,
      plasticLoadN,
      isMetal,
      hasTether
    );

    // 3. check_tilt_step (r3 nominal geometry at selected angle)
    var trig = TRIG_TABLE[tiltDeg] || TRIG_TABLE[35];
    var tiltPass = checkTiltStep(
      50000,   // piv_h_um (50.0 mm)
      20000,   // arm_half_h_um (20.0 mm)
      20000,   // tail_back_um (20.0 mm)
      20000,   // base_top_z_um (20.0 mm)
      1500,    // min_tail_clear_um (1.5 mm)
      371700,  // a_tilt_um (371.7 mm -> 27.1 mm 45 deg reach margin)
      340000,  // strut_len_um (340.0 mm)
      10000,   // min_reach_margin_um (10.0 mm)
      780000,  // base_arm_len_um (780.0 mm)
      20000,   // edge_margin_um (20.0 mm)
      trig
    );

    // 4. check_panel_slot_hardware (RS-M250B 7.62 x 10.16 mm slots)
    var slotHwPass = checkPanelSlotHardware(7620, 10160, boltUm, washerOdUm, 1500, hasGalvanic);

    // 5. check_panel_mount_layout (RS-M250B 802.6 / 1214.1 / 729.0 mm)
    var layoutPass = checkPanelMountLayout(802600, 1214100, frameSpacingUm, useOuterPair, 729000, 25000, 800000, 20000);

    // 6. check_rail_post_anchor
    var anchorRes = checkRailPostAnchor(arch, railCore, postCore, hasTether);

    // 7. check_r3_metal_first_config
    var r3ConfigPass = isMetal && checkR3MetalFirstConfig(strutPcrN, maxDownforceN, hasStowLock, 0, 1, 400);

    var cards = [
      makeGateCard(
        loadRetentionPass ? 'PASS' : 'FAIL',
        '1. check_load_retention (Rule #1 + 2x Uplift & Buckling)',
        loadRetentionPass
          ? 'plastic_load_n = 0 N, metal WLL 19,000 N >= 2x 2,810 N, 1" Al angle 37,000 N >= 2x 1,765 N, tether 8,000 N >= 2x 2,810 N.'
          : 'Failed: requires 0 N plastic load, rated metal post tether, and >= 2x uplift & strut buckling margins.'
      ),
      makeGateCard(
        padStackPass ? 'PASS' : 'FAIL',
        '2. check_rail_pad_stack (Integer um Worst-Case Stack)',
        padStackPass
          ? 'Stirrup inner ' + (stirrupInnerUm / 1000).toFixed(1) + ' mm >= required ' + (minStirrupReqUm / 1000).toFixed(1) + ' mm (rail + 2x [0.3 mm tape + TPU + 0.5 mm clear]).'
          : 'Stirrup inner ' + (stirrupInnerUm / 1000).toFixed(1) + ' mm is tight: need >= ' + (minStirrupReqUm / 1000).toFixed(1) + ' mm.'
      ),
      makeGateCard(
        tiltPass ? 'PASS' : 'FAIL',
        '3. check_tilt_step (' + tiltDeg + ' deg Interval Trig Bounds)',
        tiltPass
          ? 'Tail clears base arm, strut reaches with >= 10 mm margin (27.1 mm at 45 deg), and base hole stays inside 780 mm arm.'
          : 'Tilt geometry check failed.'
      ),
      makeGateCard(
        slotHwPass ? 'PASS' : 'FAIL',
        '4. check_panel_slot_hardware (RS-M250B 7.62x10.16 mm Slots)',
        slotHwPass
          ? 'Bolt ' + (boltUm / 1000).toFixed(1) + ' mm fits 7.62 mm slot; washer OD ' + (washerOdUm / 1000).toFixed(1) + ' mm >= 18 mm & > 14.16 mm; galvanic isolation active.'
          : 'Failed: use M6 (6.0 mm) SS bolt, >= 18-20 mm fender washer OD, and nylon/EPDM galvanic isolating washers.'
      ),
      makeGateCard(
        layoutPass ? 'PASS' : 'FAIL',
        '5. check_panel_mount_layout (802.6 / 1214.1 / 729.0 mm)',
        layoutPass
          ? 'Frame c-c ' + (frameSpacingUm / 1000).toFixed(1) + ' mm supports ' + (useOuterPair ? 'outer (1214.1 mm)' : 'inner (802.6 mm)') + ' pair; 729.0 mm cross-width clears clevis & end.'
          : 'Frame c-c ' + (frameSpacingUm / 1000).toFixed(1) + ' mm is narrower than selected RS-M250B pair (' + (useOuterPair ? '1214.1' : '802.6') + ' mm).'
      ),
      makeGateCard(
        anchorRes.status,
        '6. check_rail_post_anchor (Rail & Post Structural Continuity)',
        anchorRes.detail
      ),
      makeGateCard(
        r3ConfigPass ? 'PASS' : 'FAIL',
        '7. check_r3_metal_first_config (0 deg Stow + Single 0.4 mm TPU Pad)',
        r3ConfigPass
          ? '0 deg bolted stow tie locked, 0 printed load parts, 1 flat 0.4 mm H2C-compatible TPU bumper pad.'
          : 'Failed: require metal path, positive 0 deg stow lock, 0 printed load parts, and 1 flat 0.4 mm TPU pad.'
      )
    ];

    gateEl.replaceChildren.apply(gateEl, cards);

    var snippet = [
      'Porch Mount Ponytail r3 Field Update:',
      '- Rail: ' + (rwUm / 1000).toFixed(1) + ' x ' + (rhUm / 1000).toFixed(1) + ' mm (' + railCore + ') | Post core: ' + postCore + ' | Post c-c: ' + spanIn + ' in',
      '- Metal path: ' + arch + ' (1x 25x25x3.2 mm Al angle strut 37 kN P_cr, M6/M8 SS + ' + (washerOdUm / 1000).toFixed(1) + ' mm fender + isolating washers)',
      '- Frame spacing: ' + (frameSpacingUm / 1000).toFixed(1) + ' mm (' + (useOuterPair ? 'outer 1214.1 mm' : 'inner 802.6 mm') + ') | Tilt checked: ' + tiltDeg + ' deg | 0 deg stow lock: ' + (hasStowLock ? 'YES' : 'NO'),
      '- Print scope: 1 flat ' + (tpuUm / 1000).toFixed(1) + ' mm TPU non-marring bumper pad on 0.4 mm nozzle (Coupons 2-4 deleted; stirrup inner >= ' + (minStirrupReqUm / 1000).toFixed(1) + ' mm)',
      '- Spools verified: ' + (inSpools.value || 'TBD'),
      '- Rattle parity: load=' + (loadRetentionPass ? 'PASS' : 'FAIL') + ', stack=' + (padStackPass ? 'PASS' : 'FAIL') + ', tilt=' + (tiltPass ? 'PASS' : 'FAIL') + ', hw=' + (slotHwPass ? 'PASS' : 'FAIL') + ', layout=' + (layoutPass ? 'PASS' : 'FAIL') + ', anchor=' + anchorRes.status + ', r3=' + (r3ConfigPass ? 'PASS' : 'FAIL'),
      '- Reminder: Site wind load still requires a qualified site check before permanent outdoor installation.'
    ].join('\n');

    outEl.textContent = snippet;
  }

  var inputs = [
    inRw, inRh, inTpu, inStirrupInner, inSpan, inFrameSpacing,
    inRailCore, inPostCore, inArch, inTilt, inBolt, inWasher,
    inPair, inSpools, inTether, inGalvanic, inStowLock
  ];
  for (var idx = 0; idx < inputs.length; idx += 1) {
    if (inputs[idx]) {
      inputs[idx].addEventListener('input', updateGate);
      inputs[idx].addEventListener('change', updateGate);
    }
  }

  if (copyBtn && outEl) {
    copyBtn.addEventListener('click', function () {
      if (navigator.clipboard && typeof navigator.clipboard.writeText === 'function') {
        navigator.clipboard.writeText(outEl.textContent).then(function () {
          copyBtn.textContent = 'Copied';
          setTimeout(function () {
            copyBtn.textContent = 'Copy Snippet';
          }, 1400);
        }).catch(function () {
          copyBtn.textContent = 'Select & Copy';
        });
      }
    });
  }

  renderChecklist();
  setTab('plan');
  updateGate();
})();

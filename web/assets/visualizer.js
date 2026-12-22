(function () {
  'use strict';

  var dyn = document.getElementById('dynamic-rig');
  var SVG_NS = dyn ? dyn.namespaceURI : '';
  var mode = 'r3';
  var tilt = 35;

  var btnR2 = document.getElementById('btn-r2');
  var btnR3 = document.getElementById('btn-r3');
  var tiltBtns = Array.prototype.slice.call(document.querySelectorAll('.tilt-btn'));
  var statRule1 = document.getElementById('stat-rule1');
  var statStrut = document.getElementById('stat-strut');
  var statRattle = document.getElementById('stat-rattle');

  if (!btnR2 || !btnR3 || !dyn || !statRule1 || !statStrut || !statRattle) {
    return;
  }

  var PIV_X = 124;
  var PIV_Y = 178;
  var BASE_Y = 195;
  var ARM_LEN = 228;
  var A_TILT = 122;

  var R2_DATA = {
    0: { boltN: 3562, strutN: 9627, note: '0 deg stow: no tie bolt (8.5 deg grazing)' },
    20: { boltN: 4949, strutN: 1765, note: 'Flat bars fold 2.7x (1,765 N vs 662 N)' },
    35: { boltN: 6410, strutN: 1416, note: 'M5 bolt 6,410 N > 6,390 N A2-70 yield' },
    45: { boltN: 7532, strutN: 1692, note: 'M5 7,532 N yield + 7.1 mm reach margin' }
  };

  var R3_DATA = {
    0: { boltN: 0, strutN: 0, note: 'Positive 0 deg bolted stow tie engaged' },
    20: { boltN: 0, strutN: 1765, note: '21.0x Euler margin (37 kN vs 1,765 N max)' },
    35: { boltN: 0, strutN: 1416, note: '26.1x Euler margin (37 kN vs 1,416 N)' },
    45: { boltN: 0, strutN: 1692, note: '21.9x margin · 27.1 mm reach clearance' }
  };

  function svgEl(tag, attrs, text) {
    var el = document.createElementNS(SVG_NS, tag);
    if (attrs) {
      var keys = Object.keys(attrs);
      for (var i = 0; i < keys.length; i += 1) {
        el.setAttribute(keys[i], String(attrs[keys[i]]));
      }
    }
    if (text !== undefined) {
      el.textContent = text;
    }
    return el;
  }

  function setStatusText(el, badgeText, statusClass) {
    el.textContent = badgeText;
    el.className = 'stat-value ' + statusClass;
  }

  function render() {
    var isR2 = mode === 'r2';

    btnR2.className = isR2 ? 'btn btn-bad' : 'btn';
    btnR2.setAttribute('aria-pressed', isR2 ? 'true' : 'false');
    btnR3.className = !isR2 ? 'btn btn-ok' : 'btn';
    btnR3.setAttribute('aria-pressed', !isR2 ? 'true' : 'false');

    for (var i = 0; i < tiltBtns.length; i += 1) {
      var b = tiltBtns[i];
      var active = Number(b.dataset.tilt) === tilt;
      b.className = active ? 'btn btn-mono tilt-btn btn-primary' : 'btn btn-mono tilt-btn';
      b.setAttribute('aria-pressed', active ? 'true' : 'false');
    }

    var rad = (tilt * Math.PI) / 180;
    var strutTopX = PIV_X + A_TILT * Math.cos(rad);
    var strutTopY = PIV_Y - A_TILT * Math.sin(rad);
    var strutLen = isR2 ? 106 : 114;
    var dz = BASE_Y - strutTopY;
    var dx = Math.sqrt(Math.max(400, strutLen * strutLen - dz * dz));
    var strutBaseX = Math.min(368, strutTopX + dx);

    var nodes = [];

    nodes.push(svgEl('rect', {
      x: 110, y: BASE_Y - 6, width: 274, height: 12, rx: 2,
      class: 'svg-base-arm'
    }));

    if (isR2) {
      nodes.push(svgEl('rect', {
        x: 198, y: 189, width: 70, height: 50, rx: 4,
        class: 'svg-bad-fill'
      }));
      nodes.push(svgEl('text', {
        x: 248, y: 254, 'text-anchor': 'middle', class: 'svg-label-bad'
      }, '[FAIL] PET-GF15 Saddle (100% load)'));

      nodes.push(svgEl('line', {
        x1: 86, y1: 195, x2: 112, y2: 195,
        class: 'svg-warn-stroke', 'marker-end': 'url(#arr-warn)'
      }));
      nodes.push(svgEl('text', {
        x: 99, y: 165, 'text-anchor': 'middle', class: 'svg-label-warn'
      }, 'No Tether'));
    } else {
      nodes.push(svgEl('line', {
        x1: 66, y1: 195, x2: 270, y2: 195,
        class: 'svg-ok-stroke', 'stroke-width': '4'
      }));
      nodes.push(svgEl('rect', {
        x: 199, y: 190, width: 68, height: 49, rx: 4,
        class: 'svg-ok-loop'
      }));
      nodes.push(svgEl('rect', {
        x: 204, y: 200, width: 58, height: 34, rx: 2,
        class: 'svg-tpu-pad'
      }));
      nodes.push(svgEl('line', {
        x1: 114, y1: 192, x2: 72, y2: 250,
        class: 'svg-ok-stroke', 'stroke-width': '2.5', 'marker-end': 'url(#arr-ok)'
      }));
      nodes.push(svgEl('text', {
        x: 256, y: 254, 'text-anchor': 'middle', class: 'svg-label-ok'
      }, '[PASS] Metal Ledger / Stirrup + 0.4 mm TPU'));
    }

    nodes.push(svgEl('line', {
      x1: strutTopX, y1: strutTopY, x2: strutBaseX, y2: BASE_Y,
      class: isR2 ? 'svg-bad-stroke' : 'svg-ok-stroke',
      'stroke-width': isR2 ? '3' : '5'
    }));

    var panelGroup = svgEl('g', {
      transform: 'translate(' + PIV_X + ', ' + PIV_Y + ') rotate(' + (-tilt) + ')'
    });
    panelGroup.appendChild(svgEl('rect', {
      x: -10, y: -5, width: ARM_LEN + 10, height: 10, rx: 2,
      class: 'svg-tilt-arm'
    }));
    panelGroup.appendChild(svgEl('rect', {
      x: 8, y: -17, width: ARM_LEN - 14, height: 10, rx: 2,
      class: 'svg-solar-panel'
    }));
    panelGroup.appendChild(svgEl('text', {
      x: 114, y: -23, 'text-anchor': 'middle', class: 'svg-label-strong'
    }, 'RS-M250B (12.2 kg · 1540x760 mm)'));
    nodes.push(panelGroup);

    var pins = [
      [PIV_X, PIV_Y],
      [strutTopX, strutTopY],
      [strutBaseX, BASE_Y]
    ];
    for (var p = 0; p < pins.length; p += 1) {
      nodes.push(svgEl('circle', {
        cx: pins[p][0], cy: pins[p][1], r: 4.5, class: 'svg-pin'
      }));
    }

    nodes.push(svgEl('line', {
      x1: 416, y1: 68, x2: 432, y2: 36,
      class: isR2 ? 'svg-bad-stroke' : 'svg-ok-stroke',
      'stroke-width': '2.4',
      'marker-end': isR2 ? 'url(#arr-err)' : 'url(#arr-ok)'
    }));
    nodes.push(svgEl('text', {
      x: 444, y: 56,
      class: isR2 ? 'svg-label-bad' : 'svg-label-ok'
    }, isR2 ? '2.81 kN uplift -> plastic' : '2.81 kN uplift -> metal + post'));

    var d = isR2 ? R2_DATA[tilt] : R3_DATA[tilt];
    nodes.push(svgEl('text', {
      x: 416, y: 120,
      class: isR2 ? 'svg-label-bad' : 'svg-label-ok'
    }, isR2 ? '[FAIL] 3x25 flat bar: 662 N buckle' : '[PASS] 1" Al angle: 37,000 N P_cr'));
    nodes.push(svgEl('text', {
      x: 416, y: 142, class: 'svg-label-muted'
    }, d.note));
    nodes.push(svgEl('text', {
      x: 416, y: 164, class: 'svg-label-muted'
    }, isR2 ? 'Panel bolts: M5 (pulls thru 7.6x10.2 slot)' : 'M6/M8 SS + >=18-20 mm fender + isolating'));

    dyn.replaceChildren.apply(dyn, nodes);

    if (isR2) {
      setStatusText(statRule1, '[FAIL] Plastic saddle carries 100% load', 'stat-value-bad');
      setStatusText(statStrut, '[FAIL] 662 N/pair vs ' + d.strutN.toLocaleString() + ' N', 'stat-value-bad');
      setStatusText(statRattle, '[FAIL] 4 coupons · M5 pull-through', 'stat-value-bad');
    } else {
      setStatusText(statRule1, '[PASS] 0 N on plastic (Rule #1)', 'stat-value-ok');
      setStatusText(statStrut, '[PASS] 37,000 N vs ' + d.strutN.toLocaleString() + ' N', 'stat-value-ok');
      setStatusText(statRattle, '[PASS] 1 flat 0.4 mm TPU pad only', 'stat-value-ok');
    }
  }

  btnR2.addEventListener('click', function () {
    mode = 'r2';
    render();
  });

  btnR3.addEventListener('click', function () {
    mode = 'r3';
    render();
  });

  for (var i = 0; i < tiltBtns.length; i += 1) {
    (function (btn) {
      btn.addEventListener('click', function () {
        tilt = Number(btn.dataset.tilt);
        render();
      });
    })(tiltBtns[i]);
  }

  render();
})();

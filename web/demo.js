// OrbitEscrow 60-second demo — a pure state machine that mirrors the
// Soroban contract rules (same error names) so judges can run the full
// lifecycle in the browser with no wallet, no deploy and no funds.
// The real contract is contract/src/lib.rs; this file never signs anything.
(function (root, factory) {
  if (typeof module === 'object' && module.exports) module.exports = factory();
  else root.OrbitDemo = factory();
})(typeof self !== 'undefined' ? self : this, function () {
  'use strict';

  function fail(code) {
    const e = new Error(code);
    e.code = code;
    throw e;
  }

  // milestones: [{title, amount}] in XLM (demo units), deadlineDays from now.
  // startBalance: client's demo XLM. now: ms epoch (injectable for tests).
  function createDemo(opts) {
    const o = opts || {};
    const milestones = (o.milestones || []).map((m) => ({
      title: String(m.title || '').trim(),
      amount: Number(m.amount),
      released: false,
      delivered: false,
      deliveryHash: '',
      deliveredAt: 0,
    }));
    if (!milestones.length || milestones.some((m) => !m.title || !(m.amount > 0))) {
      fail('InvalidMilestones');
    }
    const days = Number(o.deadlineDays == null ? 14 : o.deadlineDays);
    if (!(days > 0)) fail('InvalidDeadline');
    // Anti-ghosting review window (mirrors contract review_window):
    // default 7 days, floor 1 hour, cap 90 days.
    const reviewDays = Number(o.reviewDays == null ? 7 : o.reviewDays);
    if (!(reviewDays >= 1 / 24 && reviewDays <= 90)) fail('InvalidReviewWindow');
    const reviewMs = reviewDays * 86400000;
    const total = milestones.reduce((s, m) => s + m.amount, 0);
    let now = o.now == null ? Date.now() : o.now;
    let deadline = now + days * 86400000;

    const state = {
      phase: 'created', // created -> funded -> closed
      funded: false,
      refunded: false,
      cancelled: false,
      milestones,
      total,
      releasedTotal: 0,
      claimReserve: 0,
      reviewDays,
      deadline,
      balances: {
        client: o.startBalance == null ? 1000 : Number(o.startBalance),
        contract: 0,
        freelancer: 0,
      },
      log: ['created: ' + milestones.length + ' milestones, total ' + total + ' XLM locked on deposit'],
    };

    function locked() {
      if (!state.funded) return 0;
      return state.refunded ? state.claimReserve : state.total - state.releasedTotal;
    }
    function claimable() {
      return state.milestones
        .filter((m) => m.delivered && !m.released && now >= m.deliveredAt + reviewMs)
        .reduce((s, m) => s + m.amount, 0);
    }
    function close(kind, returned) {
      state.refunded = true;
      state.cancelled = kind === 'cancelled';
      state.phase = 'closed';
      state.balances.contract -= returned;
      state.balances.client += returned;
      state.log.push(kind + ': ' + returned + ' XLM returned to client');
      return returned;
    }

    return {
      state,
      locked,
      now: () => now,
      deposit() {
        if (state.refunded) fail('AlreadyRefunded');
        if (state.funded) fail('AlreadyFunded');
        if (state.balances.client < state.total) fail('InsufficientBalance');
        state.balances.client -= state.total;
        state.balances.contract += state.total;
        state.funded = true;
        state.phase = 'funded';
        state.log.push('funded: client deposited ' + state.total + ' XLM into the contract');
      },
      // Freelancer anchors delivery proof (hash/URI) before payment.
      submitDelivery(index, hash) {
        if (!state.funded || state.refunded) fail('NotFunded');
        const h = String(hash || '').trim();
        if (!h || h.length > 128) fail('InvalidDeliveryHash');
        const m = state.milestones[index];
        if (!m) fail('MilestoneIndexOutOfRange');
        if (m.released) fail('MilestoneAlreadyReleased');
        if (m.delivered) fail('AlreadyDelivered');
        m.delivered = true;
        m.deliveryHash = h;
        m.deliveredAt = now;
        state.log.push('delivered: milestone "' + m.title + '" proof anchored (' + h + ')');
      },
      submitNextDelivery(hash) {
        const i = state.milestones.findIndex((m) => !m.released && !m.delivered);
        if (i === -1) fail('AlreadyDelivered');
        this.submitDelivery(i, hash || 'sha256:demo-delivery-' + i);
        return i;
      },
      release(index) {
        if (!state.funded || state.refunded) fail('NotFunded');
        const m = state.milestones[index];
        if (!m) fail('MilestoneIndexOutOfRange');
        if (m.released) fail('MilestoneAlreadyReleased');
        if (!m.delivered) fail('DeliveryNotSubmitted');
        m.released = true;
        state.releasedTotal += m.amount;
        state.balances.contract -= m.amount;
        state.balances.freelancer += m.amount;
        state.log.push('released: milestone "' + m.title + '" paid ' + m.amount + ' XLM to freelancer');
        if (state.releasedTotal === state.total) state.phase = 'closed';
      },
      releaseNext() {
        const i = state.milestones.findIndex((m) => !m.released);
        if (i === -1) fail('MilestoneAlreadyReleased');
        this.release(i);
        return i;
      },
      // Anti-ghosting auto-release (mirrors contract claim): after the
      // review window with no client approval, freelancer claims directly.
      claim(index) {
        if (!state.funded) fail('NotFunded');
        const m = state.milestones[index];
        if (!m) fail('MilestoneIndexOutOfRange');
        if (m.released) fail('MilestoneAlreadyReleased');
        if (!m.delivered) fail('DeliveryNotSubmitted');
        if (now < m.deliveredAt + reviewMs) fail('ReviewWindowNotElapsed');
        if (state.refunded) {
          if (m.amount > state.claimReserve) fail('AlreadyRefunded');
          state.claimReserve -= m.amount;
        }
        m.released = true;
        state.releasedTotal += m.amount;
        state.balances.contract -= m.amount;
        state.balances.freelancer += m.amount;
        state.log.push('claimed: review window elapsed with no approval, milestone "' + m.title + '" auto-released ' + m.amount + ' XLM to freelancer');
        if (state.releasedTotal === state.total) state.phase = 'closed';
        return m.amount;
      },
      claimNext() {
        const i = state.milestones.findIndex((m) => m.delivered && !m.released);
        if (i === -1) fail('DeliveryNotSubmitted');
        return this.claim(i);
      },
      refund() {
        if (!state.funded) fail('NotFunded');
        if (state.refunded) fail('AlreadyRefunded');
        if (now < deadline) fail('DeadlineNotReached');
        // Delivered + review elapsed = freelancer's money: reserve it.
        state.claimReserve = claimable();
        return close('refunded', state.total - state.releasedTotal - state.claimReserve);
      },
      // Mutual cancel: both parties agree, remainder returns immediately.
      cancel() {
        if (state.refunded) fail('AlreadyRefunded');
        return close('cancelled', state.funded ? state.total - state.releasedTotal : 0);
      },
      // Extend deadline: both parties agree the project needs more time.
      // Mirrors contract extend_deadline: later only, never reopen closed.
      extendDeadline(extraDays) {
        if (state.refunded) fail('AlreadyRefunded');
        const extra = Number(extraDays);
        if (!(extra > 0)) fail('InvalidDeadline');
        deadline += extra * 86400000;
        state.deadline = deadline;
        state.log.push('extended: refund deadline moved +' + extra + ' days by mutual agreement');
        return deadline;
      },
      // Demo-only clock: jump past the refund deadline.
      // Demo-only clock: jump past the review window of the first
      // delivered, unreleased milestone.
      advancePastReview() {
        const m = state.milestones.find((x) => x.delivered && !x.released);
        if (!m) fail('DeliveryNotSubmitted');
        now = Math.max(now, m.deliveredAt + reviewMs + 1000);
        state.log.push('clock: advanced past the ' + reviewDays + '-day review window, client still silent (demo only)');
        return now;
      },
      advancePastDeadline() {
        now = deadline + 1000;
        state.log.push('clock: advanced past the refund deadline (demo only)');
        return now;
      },
    };
  }

  return { createDemo };
});
